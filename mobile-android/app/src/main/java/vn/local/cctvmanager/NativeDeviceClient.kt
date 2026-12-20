package vn.local.cctvmanager

import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.InetSocketAddress
import java.net.Socket
import java.net.URL
import java.security.MessageDigest
import java.util.UUID
import java.util.concurrent.atomic.AtomicInteger

/**
 * Direct LAN device client for Android field technicians (no PC/laptop required).
 * Supports:
 * - Dahua CS4xxx / DeviceClass "TS" PoE Switches (exact-case HTTP/1.1 + CTLV binary TSP)
 * - Hikvision ISAPI (+ PSIA time fallback) via HTTP Digest MD5/SHA-256 / Basic
 * - Dahua / KBVision / IMOU HTTP CGI (NTP, HDD status, DDNS, XVR ChannelType)
 */
object NativeDeviceClient {

    private const val OK_CODE = 1879048192
    private const val UA = "Mozilla/5.0 (Linux; Android 13) AppleWebKit/537.36 Chrome/120.0 Mobile Safari/537.36"
    private val reqSeq = AtomicInteger(1)

    private fun hashHex(algo: String, input: String): String {
        val md = MessageDigest.getInstance(algo)
        val digest = md.digest(input.toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02x".format(it) }
    }

    private fun parseAuthChallenge(header: String): Map<String, String> {
        val out = LinkedHashMap<String, String>()
        val cleaned = header.replaceFirst(Regex("(?i)^digest\\s+"), "")
        cleaned.split(",").forEachIndexed { idx, part ->
            val p = part.trim()
            if (idx == 0 && p.contains('"') && !p.contains('=')) {
                out["realm"] = p.substringAfter('"').substringBefore('"')
            } else if (p.contains('=')) {
                val k = p.substringBefore('=').trim().lowercase()
                val v = p.substringAfter('=').trim().trim('"')
                out[k] = v
            }
        }
        return out
    }

    private fun buildDigest(method: String, uri: String, user: String, pass: String, chal: Map<String, String>, forceMd5D: Boolean = false): String {
        val realm = chal["realm"] ?: ""
        val nonce = chal["nonce"] ?: ""
        val opaque = chal["opaque"] ?: ""
        val qop = chal["qop"]?.split(",")?.firstOrNull()?.trim() ?: "auth"
        val algo = chal["algorithm"] ?: "MD5"
        val nc = "00000001"
        val cnonce = UUID.randomUUID().toString().replace("-", "").take(16)
        val isSha256 = algo.uppercase().contains("SHA-256") || algo.uppercase().contains("SHA2_256")
        val jAlgo = if (isSha256) "SHA-256" else "MD5"
        val ha1 = hashHex(jAlgo, "$user:$realm:$pass")
        val ha2 = hashHex(jAlgo, "$method:$uri")
        val resp = hashHex(jAlgo, "$ha1:$nonce:$nc:$cnonce:$qop:$ha2")
        val sb = StringBuilder()
        sb.append("Digest username=\"$user\",realm=\"$realm\",nonce=\"$nonce\",uri=\"$uri\",algorithm=$algo,response=\"$resp\"")
        if (opaque.isNotEmpty()) sb.append(",opaque=\"$opaque\"")
        sb.append(",qop=$qop,nc=$nc,cnonce=\"$cnonce\"")
        if (forceMd5D || algo.equals("MD5-D", true) || algo.equals("DigestMD5-D", true)) {
            val ha1Alt = hashHex("MD5", "$user:$pass:$realm")
            val resp2 = hashHex("MD5", "$ha1Alt:$nonce:$nc:$cnonce:$qop:$ha2")
            sb.append(",response2=\"$resp2\"")
        }
        return sb.toString()
    }

    /** Raw HTTP/1.1 request preserving exact header casing (avoids HTTP 403 on Dahua CS4006). */
    private fun rawHttp1(ip: String, port: Int, method: String, path: String, headers: List<Pair<String, String>>, body: ByteArray? = null): Triple<Int, Map<String, String>, String> {
        Socket().use { sock ->
            sock.connect(InetSocketAddress(ip.trim(), port), 4500)
            sock.soTimeout = 4500
            val hostHdr = if (port == 80) ip.trim() else "${ip.trim()}:$port"
            val req = StringBuilder()
            req.append("$method $path HTTP/1.1\r\nHost: $hostHdr\r\n")
            for ((k, v) in headers) req.append("$k: $v\r\n")
            if (body != null || method == "POST") req.append("Content-Length: ${body?.size ?: 0}\r\n")
            req.append("Connection: close\r\n\r\n")
            val out = sock.getOutputStream()
            out.write(req.toString().toByteArray(Charsets.UTF_8))
            if (body != null && body.isNotEmpty()) out.write(body)
            out.flush()

            val buf = ByteArray(4096)
            val baos = ByteArrayOutputStream()
            while (true) {
                val n = sock.getInputStream().read(buf)
                if (n <= 0) break
                baos.write(buf, 0, n)
            }
            val text = baos.toString("UTF-8")
            val sep = text.indexOf("\r\n\r\n")
            val head = if (sep >= 0) text.substring(0, sep) else text
            val respBody = if (sep >= 0) text.substring(sep + 4) else ""
            val lines = head.split("\r\n")
            val status = lines.firstOrNull()?.split(" ")?.getOrNull(1)?.toIntOrNull() ?: 0
            val hdrMap = LinkedHashMap<String, String>()
            for (l in lines.drop(1)) {
                val idx = l.indexOf(':')
                if (idx > 0) hdrMap[l.substring(0, idx).trim().lowercase()] = l.substring(idx + 1).trim()
            }
            return Triple(status, hdrMap, respBody)
        }
    }

    /** Verified Dahua TSP checksum (running sum with 16-bit two's complement when >= 255). */
    fun tspChecksum(bytes: ByteArray): Byte {
        var acc = 0
        for (b in bytes) {
            acc += (b.toInt() and 0xFF)
            if (acc >= 255) {
                acc = ((acc.inv() and 0xFFFF) + 1)
            }
        }
        return (acc and 0xFF).toByte()
    }

    private fun buildTspFrame(methodRef: Int, body: ByteArray): ByteArray {
        val rid = reqSeq.getAndIncrement() and 0xFFFF
        val pre = ByteArrayOutputStream()
        pre.write(byteArrayOf(0x74, 0xE0.toByte(), 0x01))
        pre.write(byteArrayOf(((rid shr 8) and 0xFF).toByte(), (rid and 0xFF).toByte()))
        pre.write(byteArrayOf(0, 0, 0, 0, 0, 0, 0, 1)) // session=1
        pre.write(byteArrayOf(0x00, 0x04, 0x00))
        pre.write(byteArrayOf(((methodRef shr 8) and 0xFF).toByte(), (methodRef and 0xFF).toByte()))
        pre.write(body)
        val raw = pre.toByteArray()
        val total = if (raw.size < 125) raw.size + 2 else raw.size + 3
        val frame = ByteArrayOutputStream()
        frame.write(raw, 0, 3)
        if (total > 127) {
            frame.write(byteArrayOf(((total and 0x7F) or 0x80).toByte(), (total shr 7).toByte()))
        } else {
            frame.write(byteArrayOf(total.toByte()))
        }
        frame.write(raw, 3, raw.size - 3)
        val beforeChk = frame.toByteArray()
        frame.write(byteArrayOf(tspChecksum(beforeChk.copyOfRange(2, beforeChk.size))))
        return frame.toByteArray()
    }

    private fun encodePropertyGet(ids: IntArray): ByteArray {
        val out = ByteArrayOutputStream()
        out.write(byteArrayOf(0x3E, 0x02))
        for (id in ids) {
            if (id <= 0xFF) {
                out.write(byteArrayOf(0x00, id.toByte()))
            } else {
                out.write(byteArrayOf(0x01, ((id shr 8) and 0xFF).toByte(), (id and 0xFF).toByte()))
            }
        }
        out.write(0x1C)
        return out.toByteArray()
    }

    private fun decodeCtlv(data: ByteArray, start: Int = 0, isArr: Boolean = false): Pair<Any, Int> {
        var pos = start
        val map = LinkedHashMap<Int, Any>()
        val list = ArrayList<Any>()
        while (pos < data.size) {
            val ctrl = data[pos++].toInt() and 0xFF
            if (ctrl == 0x1C || ctrl == 0x1F) break
            val tb = ctrl ushr 5
            val tid = ctrl and 0x1F
            val tlen = when (tb) { 0 -> 0; 1, 2, 4 -> 1; else -> 2 }
            var tag = 0
            for (i in 0 until tlen) tag = (tag shl 8) or (data[pos++].toInt() and 0xFF)
            val value: Any = when (tid) {
                0, 1, 2, 3 -> {
                    val n = when (tid) { 0 -> 1; 1 -> 2; 2 -> 4; else -> 8 }
                    var v = 0L
                    for (i in 0 until n) v = (v shl 8) or (data[pos++].toInt() and 0xFF).toLong()
                    v
                }
                4, 5, 6, 7 -> {
                    val n = when (tid) { 4 -> 1; 5 -> 2; 6 -> 4; else -> 8 }
                    var v = if ((data[pos].toInt() and 0x80) != 0) -1L else 0L
                    for (i in 0 until n) v = (v shl 8) or (data[pos++].toInt() and 0xFF).toLong()
                    v
                }
                8 -> false
                9 -> true
                in 16..23 -> {
                    val lb = when (tid) { 16, 20 -> 1; 17, 21 -> 2; 18 -> 3; 19, 22 -> 4; else -> 8 }
                    var n = 0
                    for (i in 0 until lb) n = (n shl 8) or (data[pos++].toInt() and 0xFF)
                    val s = String(data, pos, n, Charsets.UTF_8)
                    pos += n
                    s
                }
                29 -> {
                    val res = decodeCtlv(data, pos, false)
                    pos = res.second
                    res.first
                }
                30 -> {
                    val res = decodeCtlv(data, pos, true)
                    pos = res.second
                    res.first
                }
                else -> break
            }
            if (isArr) list.add(value) else map[tag] = value
        }
        return Pair(if (isArr) list else map, pos)
    }

    @Suppress("UNCHECKED_CAST")
    fun switchTsOverviewJson(ip: String, port: Int, user: String, pass: String): String {
        val p = if (port <= 0) 80 else port
        val origin = if (p == 80) "http://${ip.trim()}" else "http://${ip.trim()}:$p"
        val referer = "$origin/"
        return try {
            val (st1, h1, b1) = rawHttp1(ip, p, "GET", "/things/v1/login", listOf(
                "Custom-Authenticate" to "a", "Username" to user, "User-Agent" to UA, "Referer" to referer
            ))
            val token = when {
                st1 in 200..299 -> JSONObject(b1).optString("Token", "")
                st1 == 401 -> {
                    val chal = parseAuthChallenge(h1["custom-authenticate"] ?: h1["www-authenticate"] ?: "")
                    val auth = buildDigest("GET", "/things/v1/login", user, pass, chal, forceMd5D = true)
                    val (st2, _, b2) = rawHttp1(ip, p, "GET", "/things/v1/login", listOf(
                        "Authorization" to auth, "User-Agent" to UA, "Referer" to referer
                    ))
                    val js = JSONObject(b2)
                    if (st2 !in 200..299 || js.optInt("ErrorCode", -1) != OK_CODE) {
                        return JSONObject().put("ok", false).put("error", "Đăng nhập switch thất bại (HTTP $st2)").toString()
                    }
                    js.optString("Token", "")
                }
                else -> return JSONObject().put("ok", false).put("error", "Switch HTTP $st1").toString()
            }
            if (token.isEmpty()) return JSONObject().put("ok", false).put("error", "Token rỗng").toString()

            try {
                val frame = buildTspFrame(1, encodePropertyGet(intArrayOf(34, 50, 70, 71, 83, 224, 274, 276, 279, 280)))
                val b64 = Base64.encodeToString(frame, Base64.NO_WRAP).toByteArray(Charsets.UTF_8)
                val (st, _, body) = rawHttp1(ip, p, "POST", "/things/v1/service", listOf(
                    "Content-Type" to "plain/text",
                    "X-custom-token" to token,
                    "Origin" to origin,
                    "Referer" to referer,
                    "User-Agent" to UA
                ), b64)
                if (st !in 200..299) {
                    return JSONObject().put("ok", false).put("error", "TSP service HTTP $st").toString()
                }
                val raw = Base64.decode(body.trim(), Base64.DEFAULT)
                var pos = 3
                val fl = raw[pos++].toInt() and 0xFF
                if ((fl and 0x80) != 0) pos++
                pos += 11 // req_id(2) + session(8) + reserved(1)
                val msgType = raw[pos++].toInt() and 0xFF
                val stFlag = raw[pos++].toInt() and 0xFF
                if (stFlag == 1) pos += 4
                val payload = if (msgType == 0x84 && pos + 2 < raw.size - 1) {
                    pos += 2 // method_ref
                    decodeCtlv(raw.copyOfRange(pos, raw.size - 1), 0, false).first as Map<Int, Any>
                } else emptyMap()
                val upObj = payload[83] as? Map<Int, Any>
                val upStr = if (upObj != null) "${upObj[1] ?: 0}d ${upObj[2] ?: 0}h ${upObj[3] ?: 0}m" else "-"
                JSONObject().put("ok", true).put("overview", JSONObject().apply {
                    put("model", payload[34]?.toString() ?: "")
                    put("firmware", payload[50]?.toString() ?: "")
                    put("total_power_w", ((payload[70] as? Number)?.toDouble() ?: 0.0) / 10.0)
                    put("used_power_w", ((payload[71] as? Number)?.toDouble() ?: 0.0) / 10.0)
                    put("available_power_w", (payload[280] as? Number)?.toDouble() ?: 0.0)
                    put("uptime", upStr)
                    put("cloud_enable", payload[274] ?: 0)
                    put("cloud_state", payload[276] ?: 0)
                }).toString()
            } finally {
                runCatching {
                    rawHttp1(ip, p, "GET", "/things/v1/logout", listOf("X-custom-token" to token, "User-Agent" to UA))
                }
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi kết nối Dahua TS switch").toString()
        }
    }

    /** Generic HTTP Digest (MD5/SHA-256) / Basic request for ISAPI & Dahua CGI directly from Android. */
    private fun httpWithAuth(method: String, urlStr: String, user: String, pass: String, body: String? = null, contentType: String? = null): Pair<Int, String> {
        fun exec(authHeader: String?): HttpURLConnection {
            val conn = URL(urlStr).openConnection() as HttpURLConnection
            conn.requestMethod = method
            conn.connectTimeout = 4000
            conn.readTimeout = 4500
            if (authHeader != null) conn.setRequestProperty("Authorization", authHeader)
            if (contentType != null) conn.setRequestProperty("Content-Type", contentType)
            if (body != null) {
                conn.doOutput = true
                conn.outputStream.use { it.write(body.toByteArray(Charsets.UTF_8)) }
            }
            return conn
        }
        val c1 = exec(null)
        val code1 = c1.responseCode
        if (code1 != 401 || user.isEmpty()) {
            val stream = if (code1 in 200..299) c1.inputStream else c1.errorStream
            val txt = stream?.bufferedReader()?.readText() ?: ""
            c1.disconnect()
            return code1 to txt
        }
        val www = c1.getHeaderField("WWW-Authenticate") ?: ""
        c1.disconnect()
        val parsedUrl = URL(urlStr)
        val uri = parsedUrl.path + (parsedUrl.query?.let { "?$it" } ?: "")
        val auth = if (www.lowercase().startsWith("basic")) {
            "Basic " + Base64.encodeToString("$user:$pass".toByteArray(Charsets.UTF_8), Base64.NO_WRAP)
        } else {
            buildDigest(method, uri, user, pass, parseAuthChallenge(www))
        }
        val c2 = exec(auth)
        val code2 = c2.responseCode
        val stream = if (code2 in 200..299) c2.inputStream else c2.errorStream
        val txt = stream?.bufferedReader()?.readText() ?: ""
        c2.disconnect()
        return code2 to txt
    }

    fun nvrSetNtpJson(brand: String, ip: String, port: Int, user: String, pass: String, ntpHost: String, intervalMin: Int): String {
        val p = if (port <= 0) 80 else port
        val srv = ntpHost.ifBlank { "vn.pool.ntp.org" }
        val iv = intervalMin.coerceIn(5, 10080)
        return try {
            val bl = brand.lowercase()
            if (bl.contains("hik") || bl.contains("hilook") || bl.contains("ezviz")) {
                val (c1, _) = httpWithAuth("PUT", "http://$ip:$p/ISAPI/System/time", user, pass,
                    """<?xml version="1.0" encoding="UTF-8"?><Time version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><timeMode>NTP</timeMode><timeZone>CST-7:00:00</timeZone></Time>""",
                    "application/xml")
                if (c1 !in 200..299) return JSONObject().put("ok", false).put("error", "ISAPI timeMode HTTP $c1").toString()
                val (c2, _) = httpWithAuth("PUT", "http://$ip:$p/ISAPI/System/time/ntpServers/1", user, pass,
                    """<?xml version="1.0" encoding="UTF-8"?><NTPServer version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>1</id><addressingFormatType>hostname</addressingFormatType><hostName>$srv</hostName><portNo>123</portNo><synchronizeInterval>$iv</synchronizeInterval></NTPServer>""",
                    "application/xml")
                if (c2 !in 200..299) return JSONObject().put("ok", false).put("error", "ISAPI NTP HTTP $c2").toString()
                JSONObject().put("ok", true).put("message", "Đã bật NTP ($srv) trên Hikvision!").toString()
            } else {
                val (c, b) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/configManager.cgi?action=setConfig&NTP.Enable=true&NTP.Address=$srv&NTP.Port=123&NTP.UpdatePeriod=$iv", user, pass)
                if (c in 200..299 && !b.lowercase().contains("error")) {
                    JSONObject().put("ok", true).put("message", "Đã bật NTP ($srv) trên Dahua/KBVision!").toString()
                } else {
                    JSONObject().put("ok", false).put("error", "Dahua NTP HTTP $c: ${b.trim()}").toString()
                }
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi cấu hình NTP").toString()
        }
    }

    fun nvrGetHddJson(brand: String, ip: String, port: Int, user: String, pass: String): String {
        val p = if (port <= 0) 80 else port
        return try {
            val bl = brand.lowercase()
            if (bl.contains("hik") || bl.contains("hilook")) {
                val (c, xml) = httpWithAuth("GET", "http://$ip:$p/ISAPI/ContentMgmt/Storage/hdd", user, pass)
                if (c !in 200..299) return JSONObject().put("ok", false).put("error", "ISAPI HDD HTTP $c").toString()
                val arr = JSONArray()
                for (blk in xml.split("<hdd>").drop(1)) {
                    fun tag(t: String) = Regex("<$t>(.*?)</$t>").find(blk)?.groupValues?.get(1)?.trim() ?: ""
                    arr.put(JSONObject().put("id", tag("id")).put("status", tag("status")).put("capacity_mb", tag("capacity").toLongOrNull() ?: 0).put("free_mb", tag("freeSpace").toLongOrNull() ?: 0))
                }
                JSONObject().put("ok", true).put("hdds", arr).toString()
            } else {
                val (c, txt) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/storageDevice.cgi?action=getDeviceAllInfo", user, pass)
                if (c !in 200..299) return JSONObject().put("ok", false).put("error", "Dahua HDD HTTP $c").toString()
                JSONObject().put("ok", true).put("raw", txt.take(2000)).toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi đọc HDD").toString()
        }
    }

    fun nvrGetDdnsJson(brand: String, ip: String, port: Int, user: String, pass: String): String {
        val p = if (port <= 0) 80 else port
        return try {
            val bl = brand.lowercase()
            if (bl.contains("hik") || bl.contains("hilook")) {
                val (c, xml) = httpWithAuth("GET", "http://$ip:$p/ISAPI/System/Network/DDNS/1", user, pass)
                if (c !in 200..299) return JSONObject().put("ok", false).put("error", "ISAPI DDNS HTTP $c").toString()
                fun tag(t: String) = Regex("<$t>(.*?)</$t>").find(xml)?.groupValues?.get(1)?.trim() ?: ""
                JSONObject().put("ok", true).put("ddns", JSONObject().apply {
                    put("enabled", tag("enabled").equals("true", true))
                    put("provider", tag("provider"))
                    put("hostname", tag("hostName"))
                }).toString()
            } else {
                val (c, txt) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/configManager.cgi?action=getConfig&name=DDNS", user, pass)
                if (c !in 200..299) return JSONObject().put("ok", false).put("error", "Dahua DDNS HTTP $c").toString()
                JSONObject().put("ok", true).put("raw", txt.take(2000)).toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi đọc DDNS").toString()
        }
    }

    fun nvrGetXvrChannelsJson(ip: String, port: Int, user: String, pass: String): String {
        val p = if (port <= 0) 80 else port
        return try {
            val (c, txt) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/configManager.cgi?action=getConfig&name=ChannelType", user, pass)
            if (c !in 200..299) return JSONObject().put("ok", false).put("error", "Dahua ChannelType HTTP $c").toString()
            val arr = JSONArray()
            txt.lineSequence().forEach { line ->
                if (line.startsWith("table.ChannelType[") && line.contains("].Type=")) {
                    val idx = line.substringAfter("[").substringBefore("]").toIntOrNull() ?: return@forEach
                    arr.put(JSONObject().put("channel", idx + 1).put("mode", line.substringAfter("].Type=").trim()))
                }
            }
            JSONObject().put("ok", true).put("channels", arr).toString()
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi đọc chế độ XVR").toString()
        }
    }

    fun nvrSetXvrModeJson(ip: String, port: Int, user: String, pass: String, channel: Int, mode: String): String {
        val p = if (port <= 0) 80 else port
        val idx0 = (channel - 1).coerceAtLeast(0)
        return try {
            val (c, txt) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/configManager.cgi?action=setConfig&ChannelType[$idx0].Type=$mode", user, pass)
            if (c in 200..299 && !txt.lowercase().contains("error")) {
                JSONObject().put("ok", true).put("message", "Đã chuyển kênh #$channel → $mode (có thể cần reboot XVR)").toString()
            } else {
                JSONObject().put("ok", false).put("error", "XVR HTTP $c: ${txt.trim()}").toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi đổi chế độ XVR").toString()
        }
    }

    fun nvrGetP2pJson(brand: String, ip: String, port: Int, user: String, pass: String): String {
        val p = if (port <= 0) 80 else port
        return try {
            val bl = brand.lowercase()
            if (bl.contains("hik") || bl.contains("hilook")) {
                val (c, xml) = httpWithAuth("GET", "http://$ip:$p/ISAPI/System/Network/EZVIZ", user, pass)
                if (c !in 200..299) return JSONObject().put("ok", false).put("error", "ISAPI P2P HTTP $c").toString()
                fun tag(t: String) = Regex("<$t>(.*?)</$t>").find(xml)?.groupValues?.get(1)?.trim() ?: ""
                JSONObject().put("ok", true).put("p2p", JSONObject().apply {
                    put("enabled", tag("enabled").equals("true", true))
                    put("register_status", tag("registerStatus"))
                }).toString()
            } else {
                val (c, txt) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/configManager.cgi?action=getConfig&name=T2UServer", user, pass)
                if (c !in 200..299) return JSONObject().put("ok", false).put("error", "Dahua P2P HTTP $c").toString()
                JSONObject().put("ok", true).put("raw", txt.take(1500)).toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi đọc P2P").toString()
        }
    }

    fun nvrSetDdnsJson(
        brand: String, ip: String, port: Int, user: String, pass: String,
        enabled: Boolean, provider: String, hostname: String, ddnsUser: String, ddnsPass: String
    ): String {
        val p = if (port <= 0) 80 else port
        return try {
            val bl = brand.lowercase()
            if (bl.contains("hik") || bl.contains("hilook")) {
                val en = if (enabled) "true" else "false"
                val xml = """<?xml version="1.0" encoding="UTF-8"?><DDNS version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>1</id><enabled>$en</enabled><provider>$provider</provider><hostName>$hostname</hostName><userName>$ddnsUser</userName><password>$ddnsPass</password></DDNS>"""
                val (c, _) = httpWithAuth("PUT", "http://$ip:$p/ISAPI/System/Network/DDNS/1", user, pass, xml, "application/xml")
                if (c in 200..299) JSONObject().put("ok", true).put("message", "Đã cập nhật DDNS ($provider / $hostname)").toString()
                else JSONObject().put("ok", false).put("error", "ISAPI DDNS PUT HTTP $c").toString()
            } else {
                val en = if (enabled) "true" else "false"
                val url = "http://$ip:$p/cgi-bin/configManager.cgi?action=setConfig&DDNS[0].Enable=$en&DDNS[0].Protocol=$provider&DDNS[0].HostName=$hostname&DDNS[0].UserName=$ddnsUser&DDNS[0].Password=$ddnsPass"
                val (c, txt) = httpWithAuth("GET", url, user, pass)
                if (c in 200..299 && !txt.lowercase().contains("error")) {
                    JSONObject().put("ok", true).put("message", "Đã cập nhật DDNS ($provider / $hostname)").toString()
                } else JSONObject().put("ok", false).put("error", "Dahua DDNS HTTP $c: ${txt.trim()}").toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi lưu DDNS").toString()
        }
    }

    fun nvrSetOsdJson(brand: String, ip: String, port: Int, user: String, pass: String, channel: Int, name: String): String {
        val p = if (port <= 0) 80 else port
        val ch = channel.coerceAtLeast(1)
        val clean = name.trim()
        return try {
            val bl = brand.lowercase()
            if (bl.contains("hik") || bl.contains("hilook")) {
                val url = "http://$ip:$p/ISAPI/System/Video/inputs/channels/$ch"
                val (gc, gxml) = httpWithAuth("GET", url, user, pass)
                val body = if (gc in 200..299 && gxml.contains("<name>") && gxml.contains("</name>")) {
                    gxml.replace(Regex("<name>.*?</name>"), "<name>$clean</name>")
                } else {
                    """<?xml version="1.0" encoding="UTF-8"?><VideoInputChannel version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><id>$ch</id><name>$clean</name></VideoInputChannel>"""
                }
                val (c, _) = httpWithAuth("PUT", url, user, pass, body, "application/xml")
                if (c in 200..299) JSONObject().put("ok", true).put("message", "Đã đổi tên kênh #$ch → $clean").toString()
                else JSONObject().put("ok", false).put("error", "ISAPI OSD HTTP $c").toString()
            } else {
                val idx0 = ch - 1
                val enc = clean.replace(" ", "%20")
                val (c, txt) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/configManager.cgi?action=setConfig&ChannelTitle[$idx0].Name=$enc", user, pass)
                if (c in 200..299 && !txt.lowercase().contains("error")) {
                    JSONObject().put("ok", true).put("message", "Đã đổi tên kênh #$ch → $clean").toString()
                } else JSONObject().put("ok", false).put("error", "Dahua OSD HTTP $c: ${txt.trim()}").toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi đổi tên OSD").toString()
        }
    }

    fun nvrMuteBuzzerJson(brand: String, ip: String, port: Int, user: String, pass: String): String {
        val p = if (port <= 0) 80 else port
        return try {
            val bl = brand.lowercase()
            if (bl.contains("hik") || bl.contains("hilook")) {
                val body = """<?xml version="1.0" encoding="UTF-8"?><IOPortData version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><outputState>low</outputState></IOPortData>"""
                val (c, _) = httpWithAuth("PUT", "http://$ip:$p/ISAPI/System/IO/outputs/1/trigger", user, pass, body, "application/xml")
                if (c in 200..299) JSONObject().put("ok", true).put("message", "Đã gửi lệnh tắt còi bíp (ISAPI)").toString()
                else JSONObject().put("ok", false).put("error", "ISAPI tắt còi HTTP $c").toString()
            } else {
                val (c, txt) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/alarm.cgi?action=stopAlarm", user, pass)
                if (c in 200..299 && !txt.lowercase().contains("error")) {
                    JSONObject().put("ok", true).put("message", "Đã gửi lệnh tắt còi bíp (Dahua CGI)").toString()
                } else JSONObject().put("ok", false).put("error", "Dahua tắt còi HTTP $c").toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi tắt còi").toString()
        }
    }

    fun nvrGetEncodeJson(brand: String, ip: String, port: Int, user: String, pass: String, channel: Int): String {
        val p = if (port <= 0) 80 else port
        val ch = channel.coerceAtLeast(1)
        return try {
            val bl = brand.lowercase()
            if (bl.contains("hik") || bl.contains("hilook")) {
                val sid = ch * 100 + 1
                val (c, xml) = httpWithAuth("GET", "http://$ip:$p/ISAPI/Streaming/channels/$sid", user, pass)
                if (c !in 200..299) return JSONObject().put("ok", false).put("error", "ISAPI Encode HTTP $c").toString()
                fun tag(t: String) = Regex("<$t>(.*?)</$t>").find(xml)?.groupValues?.get(1)?.trim() ?: ""
                JSONObject().put("ok", true).put("encode", JSONObject().apply {
                    put("channel", ch)
                    put("codec", tag("videoCodecType"))
                    put("width", tag("videoResolutionWidth"))
                    put("height", tag("videoResolutionHeight"))
                    put("bitrate_kbps", tag("constantBitRate"))
                }).toString()
            } else {
                val idx0 = ch - 1
                val (c, txt) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/configManager.cgi?action=getConfig&name=Encode[$idx0]", user, pass)
                if (c !in 200..299) return JSONObject().put("ok", false).put("error", "Dahua Encode HTTP $c").toString()
                JSONObject().put("ok", true).put("raw", txt.take(1800)).toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi đọc Encode").toString()
        }
    }

    fun nvrGetLogsJson(brand: String, ip: String, port: Int, user: String, pass: String): String {
        val p = if (port <= 0) 80 else port
        return try {
            val bl = brand.lowercase()
            if (bl.contains("hik") || bl.contains("hilook")) {
                val body = """<?xml version="1.0" encoding="UTF-8"?><CMSearchDescription version="2.0" xmlns="http://www.hikvision.com/ver20/XMLSchema"><searchID>${java.util.UUID.randomUUID()}</searchID><metaId>log.hikvision.com/All</metaId><timeSpanList><timeSpan><startTime>2020-01-01T00:00:00Z</startTime><endTime>2030-01-01T00:00:00Z</endTime></timeSpan></timeSpanList><maxResults>15</maxResults><searchResultPostion>0</searchResultPostion></CMSearchDescription>"""
                val (c, xml) = httpWithAuth("POST", "http://$ip:$p/ISAPI/ContentMgmt/logSearch", user, pass, body, "application/xml")
                if (c !in 200..299) return JSONObject().put("ok", false).put("error", "ISAPI logSearch HTTP $c").toString()
                JSONObject().put("ok", true).put("raw", xml.take(2000)).toString()
            } else {
                val (c1, t1) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/log.cgi?action=startFind", user, pass)
                if (c1 !in 200..299) return JSONObject().put("ok", false).put("error", "Dahua log startFind HTTP $c1").toString()
                val tok = t1.lines().firstOrNull { it.startsWith("token=") }?.removePrefix("token=")?.trim()
                    ?: return JSONObject().put("ok", false).put("error", "Không có token log.cgi").toString()
                val (_, body) = httpWithAuth("GET", "http://$ip:$p/cgi-bin/log.cgi?action=doFind&token=$tok&count=15", user, pass)
                runCatching { httpWithAuth("GET", "http://$ip:$p/cgi-bin/log.cgi?action=stopFind&token=$tok", user, pass) }
                JSONObject().put("ok", true).put("raw", body.take(2000)).toString()
            }
        } catch (e: Exception) {
            JSONObject().put("ok", false).put("error", e.message ?: "Lỗi đọc Log").toString()
        }
    }
}

