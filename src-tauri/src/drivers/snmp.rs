//! Pure-Rust minimal SNMPv2c (RFC 1905 / RFC 3621 POWER-ETHERNET-MIB) client over UDP 161.
//! Zero external crates required — supports GET/SET for PoE switch control & status probing.

use std::net::{ToSocketAddrs, UdpSocket};
use std::time::Duration;

const TAG_INTEGER: u8 = 0x02;
const TAG_OCTET_STRING: u8 = 0x04;
const TAG_NULL: u8 = 0x05;
const TAG_OID: u8 = 0x06;
const TAG_SEQUENCE: u8 = 0x30;
const TAG_GET_REQUEST: u8 = 0xA0;
const TAG_GET_RESPONSE: u8 = 0xA2;
const TAG_SET_REQUEST: u8 = 0xA3;

/// Standard RFC 3621 POWER-ETHERNET-MIB OIDs.
pub const OID_SYS_DESCR: &[u32] = &[1, 3, 6, 1, 2, 1, 1, 1, 0];

pub fn oid_peth_admin_enable(group: u32, port: u32) -> Vec<u32> {
    // pethPsePortAdminEnable: 1=true (on), 2=false (off)
    vec![1, 3, 6, 1, 2, 1, 105, 1, 1, 1, 3, group, port]
}

pub fn oid_peth_detection_status(group: u32, port: u32) -> Vec<u32> {
    // pethPsePortDetectionStatus: 1=disabled, 2=searching, 3=deliveringPower, 4=fault, 5=test, 6=otherFault
    vec![1, 3, 6, 1, 2, 1, 105, 1, 1, 1, 6, group, port]
}

#[derive(Debug, Clone)]
pub enum BerValue {
    Integer(i64),
    OctetString(Vec<u8>),
    Null,
    Oid(Vec<u32>),
    Other(u8, Vec<u8>),
}

fn encode_len(len: usize, out: &mut Vec<u8>) {
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let mut tmp = [0u8; 8];
        let mut n = len;
        let mut idx = 8;
        while n > 0 {
            idx -= 1;
            tmp[idx] = (n & 0xFF) as u8;
            n >>= 8;
        }
        let count = 8 - idx;
        out.push(0x80 | (count as u8));
        out.extend_from_slice(&tmp[idx..]);
    }
}

fn wrap_tlv(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(2 + payload.len());
    out.push(tag);
    encode_len(payload.len(), &mut out);
    out.extend_from_slice(payload);
    out
}

fn encode_integer(val: i64) -> Vec<u8> {
    let bytes = val.to_be_bytes();
    let mut start = 0;
    while start < 7 {
        let cur = bytes[start];
        let next = bytes[start + 1];
        if (cur == 0x00 && (next & 0x80) == 0) || (cur == 0xFF && (next & 0x80) != 0) {
            start += 1;
        } else {
            break;
        }
    }
    wrap_tlv(TAG_INTEGER, &bytes[start..])
}

fn encode_oid_subid(mut v: u32, out: &mut Vec<u8>) {
    if v < 0x80 {
        out.push(v as u8);
        return;
    }
    let mut tmp = [0u8; 5];
    let mut idx = 5;
    idx -= 1;
    tmp[idx] = (v & 0x7F) as u8;
    v >>= 7;
    while v > 0 {
        idx -= 1;
        tmp[idx] = 0x80 | ((v & 0x7F) as u8);
        v >>= 7;
    }
    out.extend_from_slice(&tmp[idx..]);
}

fn encode_oid(oid: &[u32]) -> Vec<u8> {
    if oid.len() < 2 {
        return wrap_tlv(TAG_OID, &[]);
    }
    let mut body = Vec::with_capacity(oid.len() * 2);
    encode_oid_subid(oid[0] * 40 + oid[1], &mut body);
    for &sub in &oid[2..] {
        encode_oid_subid(sub, &mut body);
    }
    wrap_tlv(TAG_OID, &body)
}

fn build_snmp_packet(
    pdu_tag: u8,
    community: &str,
    request_id: i64,
    oid: &[u32],
    val_tlv: Vec<u8>,
) -> Vec<u8> {
    let mut vb_inner = encode_oid(oid);
    vb_inner.extend_from_slice(&val_tlv);
    let varbind = wrap_tlv(TAG_SEQUENCE, &vb_inner);
    let varbind_list = wrap_tlv(TAG_SEQUENCE, &varbind);

    let mut pdu_body = encode_integer(request_id);
    pdu_body.extend_from_slice(&encode_integer(0)); // error-status
    pdu_body.extend_from_slice(&encode_integer(0)); // error-index
    pdu_body.extend_from_slice(&varbind_list);
    let pdu = wrap_tlv(pdu_tag, &pdu_body);

    let mut msg_body = encode_integer(1); // SNMPv2c
    msg_body.extend_from_slice(&wrap_tlv(TAG_OCTET_STRING, community.as_bytes()));
    msg_body.extend_from_slice(&pdu);
    wrap_tlv(TAG_SEQUENCE, &msg_body)
}

fn read_tlv(buf: &[u8], pos: &mut usize) -> Option<(u8, usize, usize)> {
    if *pos >= buf.len() {
        return None;
    }
    let tag = buf[*pos];
    *pos += 1;
    if *pos >= buf.len() {
        return None;
    }
    let len_byte = buf[*pos];
    *pos += 1;
    let len = if (len_byte & 0x80) == 0 {
        len_byte as usize
    } else {
        let count = (len_byte & 0x7F) as usize;
        if count == 0 || count > 4 || *pos + count > buf.len() {
            return None;
        }
        let mut l = 0usize;
        for _ in 0..count {
            l = (l << 8) | (buf[*pos] as usize);
            *pos += 1;
        }
        l
    };
    let start = *pos;
    let end = start.checked_add(len)?;
    if end > buf.len() {
        return None;
    }
    *pos = end;
    Some((tag, start, end))
}

fn decode_integer(bytes: &[u8]) -> i64 {
    if bytes.is_empty() {
        return 0;
    }
    let mut val: i64 = if (bytes[0] & 0x80) != 0 { -1 } else { 0 };
    for &b in bytes {
        val = (val << 8) | (b as i64);
    }
    val
}

fn decode_oid(bytes: &[u8]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut first = true;
    while i < bytes.len() {
        let mut sub: u32 = 0;
        loop {
            if i >= bytes.len() {
                break;
            }
            let b = bytes[i];
            i += 1;
            sub = (sub << 7) | ((b & 0x7F) as u32);
            if (b & 0x80) == 0 {
                break;
            }
        }
        if first {
            if sub < 40 {
                out.push(0);
                out.push(sub);
            } else if sub < 80 {
                out.push(1);
                out.push(sub - 40);
            } else {
                out.push(2);
                out.push(sub - 80);
            }
            first = false;
        } else {
            out.push(sub);
        }
    }
    out
}

fn parse_snmp_response(pkt: &[u8]) -> Result<(i64, Vec<(Vec<u32>, BerValue)>), String> {
    let mut pos = 0;
    let (tag, s, e) = read_tlv(pkt, &mut pos).ok_or("SNMP response TLV lỗi")?;
    if tag != TAG_SEQUENCE {
        return Err("SNMP response không phải SEQUENCE".to_string());
    }
    let msg = &pkt[s..e];
    let mut mp = 0;
    let _ver = read_tlv(msg, &mut mp).ok_or("Thiếu SNMP version")?;
    let _comm = read_tlv(msg, &mut mp).ok_or("Thiếu SNMP community")?;
    let (pdu_tag, ps, pe) = read_tlv(msg, &mut mp).ok_or("Thiếu SNMP PDU")?;
    if pdu_tag != TAG_GET_RESPONSE {
        return Err(format!("SNMP PDU bất thường: 0x{pdu_tag:02X}"));
    }
    let pdu = &msg[ps..pe];
    let mut pp = 0;
    let (_rt, rs, re) = read_tlv(pdu, &mut pp).ok_or("Thiếu request-id")?;
    let req_id = decode_integer(&pdu[rs..re]);
    let (_et, es, ee) = read_tlv(pdu, &mut pp).ok_or("Thiếu error-status")?;
    let err_status = decode_integer(&pdu[es..ee]);
    let (_it, is, ie) = read_tlv(pdu, &mut pp).ok_or("Thiếu error-index")?;
    let err_index = decode_integer(&pdu[is..ie]);
    if err_status != 0 {
        return Err(format!("SNMP thiết bị báo lỗi status={err_status}, index={err_index}"));
    }
    let (vbl_tag, vls, vle) = read_tlv(pdu, &mut pp).ok_or("Thiếu VarBindList")?;
    if vbl_tag != TAG_SEQUENCE {
        return Err("VarBindList không hợp lệ".to_string());
    }
    let vbl = &pdu[vls..vle];
    let mut vp = 0;
    let mut vars = Vec::new();
    while vp < vbl.len() {
        let Some((vb_tag, vbs, vbe)) = read_tlv(vbl, &mut vp) else { break };
        if vb_tag != TAG_SEQUENCE {
            continue;
        }
        let vb = &vbl[vbs..vbe];
        let mut bp = 0;
        let Some((ot, os, oe)) = read_tlv(vb, &mut bp) else { continue };
        if ot != TAG_OID {
            continue;
        }
        let oid = decode_oid(&vb[os..oe]);
        let Some((vt, vs, ve)) = read_tlv(vb, &mut bp) else { continue };
        let val = match vt {
            TAG_INTEGER => BerValue::Integer(decode_integer(&vb[vs..ve])),
            TAG_OCTET_STRING => BerValue::OctetString(vb[vs..ve].to_vec()),
            TAG_NULL => BerValue::Null,
            TAG_OID => BerValue::Oid(decode_oid(&vb[vs..ve])),
            other => BerValue::Other(other, vb[vs..ve].to_vec()),
        };
        vars.push((oid, val));
    }
    Ok((req_id, vars))
}

fn snmp_exchange_sync(
    host: &str,
    port: u16,
    community: &str,
    pdu_tag: u8,
    oid: &[u32],
    val_tlv: Vec<u8>,
    timeout_ms: u64,
) -> Result<BerValue, String> {
    let p = if port == 0 { 161 } else { port };
    let target = format!("{}:{p}", host.trim());
    let addr = target
        .to_socket_addrs()
        .map_err(|e| format!("SNMP địa chỉ lỗi: {e}"))?
        .next()
        .ok_or_else(|| "Không phân giải được địa chỉ SNMP".to_string())?;
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("SNMP bind lỗi: {e}"))?;
    let _ = sock.set_read_timeout(Some(Duration::from_millis(timeout_ms)));
    let _ = sock.set_write_timeout(Some(Duration::from_millis(timeout_ms)));

    let req_id = (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.subsec_nanos() & 0x7FFF_FFFF)
        .unwrap_or(1234)) as i64;
    let pkt = build_snmp_packet(pdu_tag, community, req_id, oid, val_tlv);
    sock.send_to(&pkt, addr)
        .map_err(|e| format!("SNMP gửi gói lỗi: {e}"))?;

    let mut buf = [0u8; 4096];
    let (n, _) = sock
        .recv_from(&mut buf)
        .map_err(|e| format!("SNMP không phản hồi từ {target}: {e}"))?;
    let (_rid, vars) = parse_snmp_response(&buf[..n])?;
    let (_o, v) = vars
        .into_iter()
        .next()
        .ok_or_else(|| "SNMP response rỗng".to_string())?;
    Ok(v)
}

pub fn snmp_get_str_sync(
    host: &str,
    port: u16,
    community: &str,
    oid: &[u32],
    timeout_ms: u64,
) -> Result<String, String> {
    let val = snmp_exchange_sync(
        host,
        port,
        community,
        TAG_GET_REQUEST,
        oid,
        wrap_tlv(TAG_NULL, &[]),
        timeout_ms,
    )?;
    match val {
        BerValue::OctetString(b) => Ok(String::from_utf8_lossy(&b).trim().to_string()),
        BerValue::Integer(i) => Ok(i.to_string()),
        BerValue::Null => Ok(String::new()),
        BerValue::Other(t, _) => Err(format!("SNMP kiểu không mong đợi (0x{t:02X})")),
        BerValue::Oid(v) => Ok(v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(".")),
    }
}

pub fn snmp_get_int_sync(
    host: &str,
    port: u16,
    community: &str,
    oid: &[u32],
    timeout_ms: u64,
) -> Result<i64, String> {
    let val = snmp_exchange_sync(
        host,
        port,
        community,
        TAG_GET_REQUEST,
        oid,
        wrap_tlv(TAG_NULL, &[]),
        timeout_ms,
    )?;
    match val {
        BerValue::Integer(i) => Ok(i),
        BerValue::Other(t, _) => Err(format!("SNMP không hỗ trợ OID (tag=0x{t:02X})")),
        _ => Err("SNMP giá trị không phải INTEGER".to_string()),
    }
}

pub fn snmp_set_int_sync(
    host: &str,
    port: u16,
    community: &str,
    oid: &[u32],
    new_val: i64,
    timeout_ms: u64,
) -> Result<i64, String> {
    let val = snmp_exchange_sync(
        host,
        port,
        community,
        TAG_SET_REQUEST,
        oid,
        encode_integer(new_val),
        timeout_ms,
    )?;
    match val {
        BerValue::Integer(i) => Ok(i),
        _ => Ok(new_val),
    }
}

/// Reads RFC 3621 PoE port status (`admin_enable`, `detection_status`) over SNMPv2c.
pub fn snmp_get_poe_port_status_sync(
    host: &str,
    port: u16,
    community: &str,
    poe_port: u16,
) -> Result<serde_json::Value, String> {
    let admin = snmp_get_int_sync(host, port, community, &oid_peth_admin_enable(1, poe_port as u32), 1500)?;
    let det = snmp_get_int_sync(host, port, community, &oid_peth_detection_status(1, poe_port as u32), 1500)
        .unwrap_or(0);
    let det_label = match det {
        1 => "disabled",
        2 => "searching",
        3 => "deliveringPower",
        4 => "fault",
        5 => "test",
        6 => "otherFault",
        _ => "unknown",
    };
    Ok(serde_json::json!({
        "port": poe_port,
        "admin_enabled": admin == 1,
        "detection_status": det,
        "detection_label": det_label,
    }))
}

/// Power-cycles a PoE switch port using standard RFC 3621 `pethPsePortAdminEnable` (`2` -> sleep -> `1`).
pub async fn snmp_power_cycle_port(
    host: &str,
    port: u16,
    community_write: &str,
    poe_port: u16,
    off_ms: u64,
) -> Result<String, String> {
    let h = host.trim().to_string();
    let comm = if community_write.trim().is_empty() {
        "private".to_string()
    } else {
        community_write.trim().to_string()
    };
    let oid = oid_peth_admin_enable(1, poe_port as u32);
    let h1 = h.clone();
    let c1 = comm.clone();
    let o1 = oid.clone();
    tokio::task::spawn_blocking(move || snmp_set_int_sync(&h1, port, &c1, &o1, 2, 2000))
        .await
        .map_err(|e| e.to_string())??;

    tokio::time::sleep(Duration::from_millis(off_ms.clamp(1000, 10000))).await;

    let h2 = h.clone();
    let c2 = comm;
    let o2 = oid;
    tokio::task::spawn_blocking(move || snmp_set_int_sync(&h2, port, &c2, &o2, 1, 2000))
        .await
        .map_err(|e| e.to_string())??;

    Ok(format!(
        "Đã khởi động lại nguồn PoE cổng #{poe_port} trên {h} qua SNMPv2c (RFC 3621)"
    ))
}
