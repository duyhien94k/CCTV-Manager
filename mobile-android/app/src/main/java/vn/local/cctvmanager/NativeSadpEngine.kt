package vn.local.cctvmanager

import android.content.Context
import android.net.wifi.WifiManager
import org.json.JSONArray
import org.json.JSONObject
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Socket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.UUID

/**
 * Native Android Clean-Room SADP / DHIP / ONVIF Engine (GPLv3).
 * Runs directly on the Android technician's phone over Wi-Fi/LAN without needing a laptop!
 */
class NativeSadpEngine(private val context: Context) {

    private fun extractTag(xml: String, tag: String): String {
        val open = "<$tag>"
        val close = "</$tag>"
        val s = xml.indexOf(open)
        if (s >= 0) {
            val e = xml.indexOf(close, s + open.length)
            if (e > s) return xml.substring(s + open.length, e).trim()
        }
        return ""
    }

    private fun buildDhipPacket(jsonStr: String): ByteArray {
        val body = jsonStr.toByteArray(Charsets.UTF_8)
        val bb = ByteBuffer.allocate(32 + body.size).order(ByteOrder.LITTLE_ENDIAN)
        bb.put(byteArrayOf(0x20, 0x00, 0x00, 0x00, 0x44, 0x48, 0x49, 0x50))
        bb.put(ByteArray(8))
        bb.putInt(body.size)
        bb.putInt(0)
        bb.putInt(body.size)
        bb.putInt(0)
        bb.put(body)
        return bb.array()
    }

    fun discoverJson(): String {
        val wifi = context.applicationContext.getSystemService(Context.WIFI_SERVICE) as? WifiManager
        val lock = wifi?.createMulticastLock("cctv_sadp_lock")
        lock?.setReferenceCounted(true)
        try {
            lock?.acquire()
            val found = LinkedHashMap<String, JSONObject>()
            val sock = DatagramSocket()
            sock.broadcast = true
            sock.soTimeout = 200

            val mcast = InetAddress.getByName("239.255.255.250")
            val sadpProbe = """<?xml version="1.0" encoding="utf-8"?><Probe><Uuid>${UUID.randomUUID()}</Uuid><Types>inquiry</Types></Probe>""".toByteArray()
            val dhipProbe = buildDhipPacket("""{"method":"DHDiscover.search","params":{"mac":"","uni":1}}""")
            val onvifProbe = """<?xml version="1.0" encoding="UTF-8"?><e:Envelope xmlns:e="http://www.w3.org/2003/05/soap-envelope" xmlns:w="http://schemas.xmlsoap.org/ws/2004/08/addressing" xmlns:d="http://schemas.xmlsoap.org/ws/2005/04/discovery" xmlns:dn="http://www.onvif.org/ver10/network/wsdl"><e:Header><w:MessageID>uuid:${UUID.randomUUID()}</w:MessageID><w:To e:mustUnderstand="true">urn:schemas-xmlsoap-org:ws:2005:04/discovery</w:To><w:Action a:mustUnderstand="true" xmlns:a="http://schemas.xmlsoap.org/ws/2004/08/addressing">http://schemas.xmlsoap.org/ws/2005/04/discovery/Probe</w:Action></e:Header><e:Body><d:Probe><d:Types>dn:NetworkVideoTransmitter</d:Types></d:Probe></e:Body></e:Envelope>""".toByteArray()

            val bcast = InetAddress.getByName("255.255.255.255")
            val xmeyeProbe = ByteArray(20).apply {
                this[0] = 0xFF.toByte()
                this[14] = 0xFA.toByte()
                this[15] = 0x05.toByte()
            }

            repeat(2) {
                runCatching { sock.send(DatagramPacket(sadpProbe, sadpProbe.size, mcast, 37020)) }
                runCatching { sock.send(DatagramPacket(sadpProbe, sadpProbe.size, bcast, 37020)) }
                runCatching { sock.send(DatagramPacket(dhipProbe, dhipProbe.size, mcast, 37810)) }
                runCatching { sock.send(DatagramPacket(dhipProbe, dhipProbe.size, bcast, 37810)) }
                runCatching { sock.send(DatagramPacket(onvifProbe, onvifProbe.size, mcast, 3702)) }
                runCatching { sock.send(DatagramPacket(xmeyeProbe, xmeyeProbe.size, bcast, 34569)) }
                Thread.sleep(120)
            }

            val buf = ByteArray(8192)
            val deadline = System.currentTimeMillis() + 2300
            while (System.currentTimeMillis() < deadline) {
                val pkt = DatagramPacket(buf, buf.size)
                try {
                    sock.receive(pkt)
                    val srcIp = pkt.address.hostAddress ?: ""
                    val raw = String(pkt.data, 0, pkt.length, Charsets.UTF_8)

                    if (raw.contains("<ProbeMatch>") && (raw.contains("<DeviceSN>") || raw.contains("<MAC>"))) {
                        val ip = extractTag(raw, "IPv4Address").ifEmpty { srcIp }
                        val mac = extractTag(raw, "MAC").uppercase()
                        val key = mac.ifEmpty { ip }
                        found[key] = JSONObject().apply {
                            put("id", key)
                            put("protocol", "SADP")
                            put("brand", "Hikvision")
                            put("model", extractTag(raw, "DeviceDescription").ifEmpty { "Hikvision" })
                            put("ip", ip)
                            put("subnet_mask", extractTag(raw, "IPv4SubnetMask").ifEmpty { "255.255.255.0" })
                            put("gateway", extractTag(raw, "IPv4Gateway"))
                            put("mac", mac)
                            put("serial", extractTag(raw, "DeviceSN"))
                            put("firmware", extractTag(raw, "SoftwareVersion"))
                            put("http_port", extractTag(raw, "HttpPort").toIntOrNull() ?: 80)
                            put("dhcp", extractTag(raw, "DHCP").equals("true", true))
                            put("activated", !extractTag(raw, "Activated").equals("false", true))
                        }
                    } else if (raw.indexOf('{') >= 0) {
                        val js = raw.substring(raw.indexOf('{'))
                        runCatching {
                            val root = JSONObject(js)
                            val params = root.optJSONObject("params")
                            val dev = params?.optJSONObject("deviceInfo")
                            val xm = root.optJSONObject("NetWork.NetCommon")
                            if (dev != null) {
                                val ipv4 = dev.optJSONObject("IPv4Address")
                                val ip = ipv4?.optString("IPAddress", "")?.ifEmpty { srcIp } ?: srcIp
                                val mac = params.optString("mac", "")
                                    .ifEmpty { root.optString("mac", "") }
                                    .uppercase()
                                val model = dev.optString("DeviceType", dev.optString("MachineName", "Dahua"))
                                val rawClass = dev.optString("DeviceClass", "")
                                val devType = if (rawClass.equals("TS", true)) "PoE Switch" else rawClass.ifEmpty { "IPC/NVR" }
                                val brand = if (model.uppercase().startsWith("IPC-")) "IMOU" else "Dahua"
                                val key = mac.ifEmpty { ip }
                                found[key] = JSONObject().apply {
                                    put("id", key)
                                    put("protocol", "DHIP")
                                    put("brand", brand)
                                    put("model", model)
                                    put("device_type", devType)
                                    put("ip", ip)
                                    put("subnet_mask", ipv4?.optString("SubnetMask", "255.255.255.0") ?: "255.255.255.0")
                                    put("gateway", ipv4?.optString("DefaultGateway", "") ?: "")
                                    put("mac", mac)
                                    put("serial", dev.optString("SerialNo", ""))
                                    put("firmware", dev.optString("Version", ""))
                                    put("http_port", dev.optInt("HttpPort", 80))
                                    put("dhcp", ipv4?.optBoolean("DhcpEnable", false) ?: false)
                                    put("activated", dev.optInt("Init", 1) != 0)
                                }
                            } else if (xm != null) {
                                fun decodeIp(s: String): String {
                                    val t = s.trim()
                                    if (t.contains('.')) return t
                                    val hx = t.removePrefix("0x").removePrefix("0X")
                                    val n = hx.toLongOrNull(16) ?: return ""
                                    return "${n and 0xFF}.${(n shr 8) and 0xFF}.${(n shr 16) and 0xFF}.${(n shr 24) and 0xFF}"
                                }
                                val ip = decodeIp(xm.optString("HostIP", "")).ifEmpty { srcIp }
                                val mac = xm.optString("MAC", "").uppercase()
                                val key = mac.ifEmpty { ip }
                                found[key] = JSONObject().apply {
                                    put("id", key)
                                    put("protocol", "DVRIP")
                                    put("brand", "XMEye")
                                    put("model", xm.optString("HostName", "XMEye / DVRIP").ifEmpty { "XMEye / DVRIP" })
                                    put("device_type", "DVR/IPC")
                                    put("ip", ip)
                                    put("subnet_mask", decodeIp(xm.optString("Submask", "")).ifEmpty { "255.255.255.0" })
                                    put("gateway", decodeIp(xm.optString("GateWay", "")))
                                    put("mac", mac)
                                    put("serial", xm.optString("SN", ""))
                                    put("firmware", "")
                                    put("http_port", xm.optInt("HttpPort", 80))
                                    put("dhcp", false)
                                    put("activated", true)
                                }
                            }
                        }
                    } else if (raw.contains("ProbeMatch") && raw.contains("XAddrs")) {
                        if (found.values.none { it.optString("ip") == srcIp }) {
                            found[srcIp] = JSONObject().apply {
                                put("id", srcIp)
                                put("protocol", "ONVIF")
                                put("brand", "ONVIF")
                                put("model", "ONVIF IPC")
                                put("ip", srcIp)
                                put("subnet_mask", "255.255.255.0")
                                put("gateway", "")
                                put("mac", "")
                                put("serial", "")
                                put("firmware", "")
                                put("http_port", 80)
                                put("dhcp", false)
                                put("activated", true)
                            }
                        }
                    }
                } catch (_: Exception) {
                }
            }
            sock.close()
            val arr = JSONArray()
            found.values.forEach { arr.put(it) }
            return JSONObject().put("ok", true).put("devices", arr).toString()
        } catch (e: Exception) {
            return JSONObject().put("ok", false).put("error", e.message ?: "SADP error").toString()
        } finally {
            runCatching { if (lock?.isHeld == true) lock.release() }
        }
    }

    fun modifySadpIp(mac: String, newIp: String, mask: String, gw: String, httpPort: Int, dhcp: Boolean, password: String): String {
        val xml = """<?xml version="1.0" encoding="utf-8"?><Probe><Uuid>${UUID.randomUUID()}</Uuid><Types>update</Types><PWErrorParse>true</PWErrorParse><MAC>${mac.replace(':', '-').lowercase()}</MAC><Password>$password</Password><IPv4Address>$newIp</IPv4Address><IPv4SubnetMask>$mask</IPv4SubnetMask><IPv4Gateway>$gw</IPv4Gateway><HttpPort>$httpPort</HttpPort><DHCP>$dhcp</DHCP></Probe>"""
        return sendSadpCommand(xml, "Đã gửi lệnh đổi IP qua SADP Multicast → $newIp")
    }

    fun modifyDhipIp(mac: String, newIp: String, mask: String, gw: String, httpPort: Int, dhcp: Boolean, user: String, password: String): String {
        val bodyJson = JSONObject().apply {
            put("method", "DHDiscover.modify")
            put("params", JSONObject().apply {
                put("mac", mac.lowercase())
                put("userName", user.ifBlank { "admin" })
                put("password", password)
                put("deviceInfo", JSONObject().apply {
                    put("HttpPort", if (httpPort > 0) httpPort else 80)
                    put("IPv4Address", JSONObject().apply {
                        put("DhcpEnable", dhcp)
                        put("IPAddress", newIp)
                        put("SubnetMask", mask)
                        put("DefaultGateway", gw)
                    })
                })
            })
        }.toString()
        val pktData = buildDhipPacket(bodyJson)
        return try {
            val sock = DatagramSocket()
            sock.broadcast = true
            sock.soTimeout = 1400
            val mcast = InetAddress.getByName("239.255.255.250")
            val bcast = InetAddress.getByName("255.255.255.255")
            sock.send(DatagramPacket(pktData, pktData.size, mcast, 37810))
            runCatching { sock.send(DatagramPacket(pktData, pktData.size, bcast, 37810)) }
            val buf = ByteArray(4096)
            val pkt = DatagramPacket(buf, buf.size)
            val resp = try {
                sock.receive(pkt)
                String(pkt.data, 0, pkt.length, Charsets.UTF_8)
            } catch (_: Exception) { "" }
            sock.close()
            if (resp.contains("\"result\":false")) {
                JSONObject().put("ok", false).put("error", "Thiết bị Dahua/IMOU từ chối đổi IP (kiểm tra mật khẩu)!").toString()
            } else {
                JSONObject().put("ok", true).put("message", "Đã gửi lệnh DHIP đổi IP → $newIp (quét lại sau 3 giây để xác nhận)").toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi gửi DHIP").toString()
        }
    }

    fun activateSadpDevice(mac: String, newPassword: String): String {
        val xml = """<?xml version="1.0" encoding="utf-8"?><Probe><Uuid>${UUID.randomUUID()}</Uuid><Types>activate</Types><MAC>${mac.replace(':', '-').lowercase()}</MAC><Password>$newPassword</Password></Probe>"""
        return sendSadpCommand(xml, "Đã gửi lệnh kích hoạt thiết bị ($mac)")
    }

    private fun sendSadpCommand(xml: String, okDefault: String): String {
        return try {
            val sock = DatagramSocket()
            sock.broadcast = true
            sock.soTimeout = 1800
            val mcast = InetAddress.getByName("239.255.255.250")
            val data = xml.toByteArray(Charsets.UTF_8)
            sock.send(DatagramPacket(data, data.size, mcast, 37020))
            val buf = ByteArray(4096)
            val pkt = DatagramPacket(buf, buf.size)
            val resp = try {
                sock.receive(pkt)
                String(pkt.data, 0, pkt.length, Charsets.UTF_8)
            } catch (_: Exception) { "" }
            sock.close()
            val res = extractTag(resp, "Result").lowercase()
            if (res.contains("password") || res.contains("denied")) {
                JSONObject().put("ok", false).put("error", "Sai mật khẩu quản trị thiết bị!").toString()
            } else {
                JSONObject().put("ok", true).put("message", okDefault).toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi gửi lệnh SADP").toString()
        }
    }

    fun scanPortsJson(host: String): String {
        val ports = listOf(80 to "HTTP", 443 to "HTTPS", 554 to "RTSP", 8000 to "Hikvision", 37777 to "Dahua/IMOU", 34567 to "XMeye", 8899 to "ONVIF")
        val arr = JSONArray()
        for ((p, svc) in ports) {
            val t0 = System.currentTimeMillis()
            val open = try {
                Socket().use { s -> s.connect(InetSocketAddress(host, p), 450); true }
            } catch (_: Exception) { false }
            val dt = (System.currentTimeMillis() - t0).coerceAtLeast(1)
            arr.put(JSONObject().put("port", p).put("service", svc).put("open", open).put("latency_ms", if (open) dt else 0))
        }
        return JSONObject().put("ok", true).put("host", host).put("ports", arr).toString()
    }
}
