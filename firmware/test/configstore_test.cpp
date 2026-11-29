#include <cassert>
#include <cstdio>
#include <cstring>
#include <string>
#include <vector>

// Include order matters: Arduino shim + mock NVS before configstore.
#include "Arduino.h"
#include "mock_nvs.h"
#include "mock_serial.h"

MockSerial Serial;

#include "../overlay/configstore.h"
#include "../overlay/configstore.cpp"

static int failures = 0;
#define CHECK(cond, msg) do { \
    if (!(cond)) { printf("FAIL: %s\n", msg); failures++; } \
    else { printf("ok: %s\n", msg); } \
} while (0)

static std::vector<std::string> split(const std::string& s, char d) {
    std::vector<std::string> out;
    size_t start = 0;
    while (true) {
        size_t p = s.find(d, start);
        if (p == std::string::npos) { out.push_back(s.substr(start)); break; }
        out.push_back(s.substr(start, p - start));
        start = p + 1;
    }
    return out;
}

int main() {
    mock_nvs_reset();

    // 1. load() returns defaults on empty NVS.
    Config c;
    c.load();
    CHECK(c.srv_host == "hub.freematics.com", "default srv_host");
    // 0 / empty = firmware protocol default (8081 UDP / 443 HTTPS, compiled
    // SERVER_PATH) — see configstore.cpp defaults().
    CHECK(c.srv_port == 0, "default srv_port");
    CHECK(c.srv_proto == "udp", "default srv_proto");
    CHECK(c.srv_path == "", "default srv_path");
    CHECK(c.gnss == "standalone", "default gnss");
    CHECK(c.storage == "none", "default storage");
    CHECK(c.obd == true, "default obd");
    CHECK(c.mems == true, "default mems");
    CHECK(c.wifi == false, "default wifi");
    CHECK(c.ble == false, "default ble");
    CHECK(c.httpd == false, "default httpd");
    CHECK(c.ap_ssid == "Freematics", "default ap_ssid");
    CHECK(c.motion_thr > 0.39f && c.motion_thr < 0.41f, "default motion_thr");
    CHECK(c.jumpstart_v == 14500, "default jumpstart_v");
    CHECK(c.cooling_t == 80, "default cooling_t");
    CHECK(c.max_obd_err == 5, "default max_obd_err");
    CHECK(c.srv_sync_int == 30, "default srv_sync_int");
    CHECK(c.psram == false, "default psram");
    CHECK(c.ign_rpm == false, "default ign_rpm");
    CHECK(c.pingback_int == 300, "default pingback_int");
    CHECK(c.lowbat_v == 12000, "default lowbat_v");
    CHECK(c.lowbat_cut == 11800, "default lowbat_cut");
    CHECK(c.tow_kph == 10, "default tow_kph");
    CHECK(c.tow_sec == 5, "default tow_sec");
    CHECK(c.dtc == true, "default dtc");

    // 2. save() then load() round-trips.
    c.apn = "internet";
    c.ssid = "home";
    c.wpwd = "secret";
    c.srv_port = 9999;
    c.srv_proto = "https_post";
    c.obd = false;
    c.motion_thr = 1.5f;
    c.jumpstart_v = 12000;
    c.gnss_always = true;
    c.psram = true;
    c.ign_rpm = true;
    c.lowbat_v = 11500;
    c.lowbat_cut = 0;
    c.tow_kph = 25;
    c.tow_sec = 120;
    c.dtc = false;
    c.save();

    Config c2;
    c2.load();
    CHECK(c2.apn == "internet", "roundtrip apn");
    CHECK(c2.ssid == "home", "roundtrip ssid");
    CHECK(c2.wpwd == "secret", "roundtrip wpwd");
    CHECK(c2.srv_port == 9999, "roundtrip srv_port");
    CHECK(c2.srv_proto == "https_post", "roundtrip srv_proto");
    CHECK(c2.obd == false, "roundtrip obd");
    CHECK(c2.motion_thr > 1.49f && c2.motion_thr < 1.51f, "roundtrip motion_thr");
    CHECK(c2.jumpstart_v == 12000, "roundtrip jumpstart_v");
    CHECK(c2.gnss_always == true, "roundtrip gnss_always");
    CHECK(c2.psram == true, "roundtrip psram");
    CHECK(c2.ign_rpm == true, "roundtrip ign_rpm");
    CHECK(c2.lowbat_v == 11500, "roundtrip lowbat_v");
    CHECK(c2.lowbat_cut == 0, "roundtrip lowbat_cut");
    CHECK(c2.tow_kph == 25, "roundtrip tow_kph");
    CHECK(c2.tow_sec == 120, "roundtrip tow_sec");
    CHECK(c2.dtc == false, "roundtrip dtc");

    // 3. dump() produces all 34 keys.
    String dump = c2.dump();
    std::string ds(dump.c_str());
    auto lines = split(ds, '\n');
    int keycount = 0;
    static const char* expected_keys[] = {
        "apn","ssid","wpwd","srv_host","srv_port","srv_proto","srv_path",
        "gnss","storage","obd","mems","wifi","ble","httpd","sim_pin",
        "apn_user","apn_pass","ap_ssid","ap_pwd","motion_thr","jumpstart_v","ign_rpm",
        "cooling_t","gnss_always","gnss_reset_t","max_obd_err","srv_sync_int",
        "pingback_int","lowbat_v","lowbat_cut","tow_kph","tow_sec","dtc","psram"
    };
    for (const auto& line : lines) {
        if (line.empty()) continue;
        auto eq = line.find('=');
        if (eq == std::string::npos) continue;
        std::string k = line.substr(0, eq);
        for (const char* ek : expected_keys) {
            if (k == ek) { keycount++; break; }
        }
    }
    CHECK(keycount == 34, "dump has all 34 keys");

    // 4. dump() values match.
    CHECK(ds.find("apn=internet") != std::string::npos, "dump apn value");
    CHECK(ds.find("srv_port=9999") != std::string::npos, "dump srv_port value");
    CHECK(ds.find("psram=1") != std::string::npos, "dump psram value");
    CHECK(ds.find("ign_rpm=1") != std::string::npos, "dump ign_rpm value");
    CHECK(ds.find("lowbat_v=11500") != std::string::npos, "dump lowbat_v value");
    CHECK(ds.find("dtc=0") != std::string::npos, "dump dtc value");

    // 5. set() / get() round-trip.
    CHECK(c2.set("apn", "newapn"), "set apn returns true");
    CHECK(c2.get("apn") == "newapn", "get apn after set");
    CHECK(!c2.set("nonexistent_key", "x"), "set unknown returns false");
    CHECK(c2.set("obd", "1"), "set obd");
    CHECK(c2.get("obd") == "1", "get obd after set");
    CHECK(c2.set("ign_rpm", "0"), "set ign_rpm");
    CHECK(c2.get("ign_rpm") == "0", "get ign_rpm after set");
    CHECK(c2.set("lowbat_cut", "11800") && c2.get("lowbat_cut") == "11800", "set/get lowbat_cut");
    CHECK(c2.set("tow_kph", "0") && c2.get("tow_kph") == "0", "set/get tow_kph");
    CHECK(c2.set("tow_sec", "3600") && c2.get("tow_sec") == "3600", "set/get tow_sec");
    CHECK(c2.set("lowbat_v", "12500") && c2.get("lowbat_v") == "12500", "set/get lowbat_v");
    CHECK(c2.set("dtc", "1") && c2.get("dtc") == "1", "set/get dtc");
    CHECK(!c2.set("lowbat_v", "40000"), "lowbat_v overflow rejected");

    // 6. Validation: out-of-range numerics and unknown enum tokens are
    // rejected (previously they got an OK and silently wrapped/fell back).
    CHECK(!c2.set("srv_sync_int", "40000"), "int16 overflow rejected");
    CHECK(c2.get("srv_sync_int") != "-25536", "no wrapped value stored");
    CHECK(!c2.set("srv_port", "70000"), "srv_port > 65535 rejected");
    CHECK(!c2.set("srv_port", "-1"), "srv_port negative rejected");
    CHECK(c2.set("srv_port", "443"), "valid srv_port accepted");
    CHECK(!c2.set("gnss", "bogus"), "unknown gnss token rejected");
    CHECK(c2.set("gnss", "cellular"), "valid gnss accepted");
    CHECK(!c2.set("storage", "usb"), "unknown storage token rejected");
    CHECK(!c2.set("srv_proto", "ftp"), "unknown srv_proto token rejected");
    CHECK(c2.set("srv_proto", "https_post"), "valid srv_proto accepted");
    CHECK(c2.set("pingback_int", "0"), "pingback 0 (disable) accepted");

    // 7. One-time pingback migration.
    mock_nvs_reset();
    mock_nvs_set_i16("cfg", "pingback_int", 0);
    Config::migrate();
    Config m;
    m.load();
    CHECK(m.pingback_int == 300, "stored pingback 0 migrated to 300");
    m.pingback_int = 0;
    m.save();
    Config::migrate();
    m.load();
    CHECK(m.pingback_int == 0, "pingback 0 set after migration persists");
    mock_nvs_reset();
    Config::migrate();
    m.load();
    m.pingback_int = 0;
    m.save();
    Config::migrate();
    m.load();
    CHECK(m.pingback_int == 0, "fresh device: later pingback 0 persists");
    mock_nvs_reset();
    mock_nvs_set_i16("cfg", "pingback_int", 120);
    Config::migrate();
    m.load();
    CHECK(m.pingback_int == 120, "non-zero pingback untouched");

    if (failures == 0) {
        printf("\nALL CONFIGSTORE TESTS PASSED\n");
        return 0;
    }
    printf("\n%d CONFIGSTORE TESTS FAILED\n", failures);
    return 1;
}
