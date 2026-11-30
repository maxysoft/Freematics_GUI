#include <cstdio>
#include <cstring>
#include <string>

#include "../overlay/fcm_alarms.h"

static int failures = 0;
#define CHECK(cond, msg) do { \
    if (!(cond)) { printf("FAIL: %s\n", msg); failures++; } \
    else { printf("ok: %s\n", msg); } \
} while (0)

int main() {
    char buf[40];
    uint16_t codes[] = {0x0133, 0x0420, 0x4123, 0x8001, 0xC123, 0x3FFF};
    int len = fcmFormatDtcs(codes, 2, buf, sizeof(buf));
    CHECK(strcmp(buf, "P0133;P0420") == 0 && len == 11, "dtc two P codes");
    fcmFormatDtcs(codes + 2, 3, buf, sizeof(buf));
    CHECK(strcmp(buf, "C0123;B0001;U0123") == 0, "dtc C/B/U letters");
    len = fcmFormatDtcs(codes, 6, buf, sizeof(buf));
    CHECK(len == 35 && strcmp(buf, "P0133;P0420;C0123;B0001;U0123;P3FFF") == 0, "dtc six codes fit");
    len = fcmFormatDtcs(codes, 6, buf, 14);
    CHECK(strcmp(buf, "P0133;P0420") == 0 && len == 11, "dtc truncation keeps whole codes");

    uint32_t since = 0;
    CHECK(!fcmLowBattery(11.5f, 12.0f, 1000, since), "lowbat not yet");
    CHECK(!fcmLowBattery(11.5f, 12.0f, 30999, since), "lowbat 29.999 s");
    CHECK(fcmLowBattery(11.5f, 12.0f, 31000, since), "lowbat after 30 s");
    CHECK(!fcmLowBattery(12.0f, 12.0f, 32000, since), "lowbat clears at threshold");
    CHECK(!fcmLowBattery(11.5f, 12.0f, 33000, since), "lowbat streak restarts");
    since = 0;
    CHECK(!fcmLowBattery(11.5f, 12.0f, 1000, since), "dip starts streak");
    CHECK(!fcmLowBattery(12.5f, 12.0f, 20000, since), "recovery resets streak");
    CHECK(!fcmLowBattery(11.5f, 12.0f, 40000, since), "no flag after interrupted streak");
    since = 0;
    CHECK(!fcmLowBattery(0, 12.0f, 1000, since) && !fcmLowBattery(0, 12.0f, 40000, since), "lowbat ignores 0 V");
    CHECK(!fcmLowBattery(11.5f, 0, 1000, since) && !fcmLowBattery(11.5f, 0, 40000, since), "lowbat 0 = off");
    CHECK(fcmBelow(11.7f, 11.8f) && !fcmBelow(11.8f, 11.8f) && !fcmBelow(0, 11.8f) && !fcmBelow(11.0f, 0), "cut-off predicate");

    FcmTow tw = {};
    fcmTowHit(tw, 1000);
    CHECK(!fcmTowActive(tw, true, 1000, 5) && !fcmTowActive(tw, true, 9000, 5), "single spike never fires");
    fcmTowHit(tw, 12000);
    CHECK(!fcmTowActive(tw, true, 12000, 5), "hit after 10 s gap starts new streak");
    tw = {};
    fcmTowHit(tw, 1000);
    for (uint32_t ms = 12000; ms <= 17000; ms += 1000) fcmTowHit(tw, ms);
    CHECK(fcmTowActive(tw, true, 17000, 5), "GPS glitch then 5 s of hits fires");
    CHECK(fcmTowActive(tw, true, 27000, 5), "tow holds up to 10 s after last hit");
    CHECK(!fcmTowActive(tw, true, 27001, 5), "tow ends 10 s after last hit");
    tw = {};
    for (uint32_t ms = 1000; ms <= 5999; ms += 1000) fcmTowHit(tw, ms);
    CHECK(!fcmTowActive(tw, true, 6000, 5), "streak shorter than tow_sec");
    fcmTowHit(tw, 6000);
    CHECK(fcmTowActive(tw, true, 6000, 5), "streak reaches tow_sec");
    CHECK(!fcmTowActive(tw, false, 6000, 5), "ignition on resets streak");
    fcmTowHit(tw, 7000);
    CHECK(!fcmTowActive(tw, true, 7000, 5), "streak restarts after reset");
    tw = {};
    for (uint32_t ms = 1000; ms <= 9000; ms += 1000) fcmTowHit(tw, ms);
    CHECK(!fcmTowActive(tw, true, 9000, 0), "tow_sec 0 = off");

    bool on = false, off = false;
    CHECK(!fcmDtcDue(-1, true, on, off), "dtc never without fresh RPM");
    CHECK(!fcmDtcDue(0, false, on, off), "dtc no read engine off at start");
    CHECK(fcmDtcDue(1, false, on, off), "dtc read at engine on");
    CHECK(!fcmDtcDue(1, true, on, off), "dtc not repeated while running");
    CHECK(!fcmDtcDue(-1, false, on, off), "dtc no off-read without fresh RPM");
    CHECK(fcmDtcDue(0, false, on, off), "dtc read at first RPM 0");
    CHECK(!fcmDtcDue(1, true, on, off) && !fcmDtcDue(0, false, on, off), "start-stop: nothing after off-read");
    on = false; off = false;
    CHECK(fcmDtcDue(0, true, on, off), "dtc on-read by charging voltage");

    bool wasBelow = false;
    CHECK(!fcmCutOffSkip(true, wasBelow), "first heartbeat below cut-off is sent");
    CHECK(fcmCutOffSkip(true, wasBelow) && fcmCutOffSkip(true, wasBelow), "later heartbeats below cut-off skipped");
    CHECK(!fcmCutOffSkip(false, wasBelow), "heartbeat resumes after recovery");
    CHECK(!fcmCutOffSkip(true, wasBelow), "new drop sends one heartbeat again");

    float acc[3] = {0.1f, 0.2f, 1.3f}, bias[3] = {0.1f, 0.2f, 0.9f};
    CHECK(fcmMotion2(acc, bias) > 0.159f && fcmMotion2(acc, bias) < 0.161f, "motion = |acc - bias|^2");

    uint16_t d[8];
    auto dtcs = [&](const char* resp, int max) {
        for (auto& c : d) c = 0xFFFF;
        int n = fcmParseDtcs(resp, d, max);
        static char out[64];
        fcmFormatDtcs(d, n, out, sizeof(out));
        return std::string(out);
    };
    CHECK(dtcs("43 02 01 33 04 20\r\r", 8) == "P0133;P0420", "dtc single frame");
    CHECK(dtcs("00E\r0: 43 06 01 33 04 20\r1: 01 23 02 34 03 45 04\r2: 56 00 00 00 00 00 00\r", 8)
        == "P0133;P0420;P0123;P0234;P0345;P0456", "dtc multi-frame, code straddles frames");
    CHECK(dtcs("00E\n0:430601330420\n1:01230234034504\n2:56000000000000", 8)
        == "P0133;P0420;P0123;P0234;P0345;P0456", "dtc multi-frame no spaces, \\n, no trailing newline");
    CHECK(dtcs("43 00\r43 02 01 33 04 20\r", 8) == "P0133;P0420", "dtc gearbox 43 00 before engine ECU");
    CHECK(dtcs("43 02 01 33 04 20\r43 00\r", 8) == "P0133;P0420", "dtc gearbox 43 00 after engine ECU");
    CHECK(dtcs("43 01 01 33\r43 02 01 33 04 20\r", 8) == "P0133;P0420", "dtc two ECUs deduped");
    CHECK(dtcs("00A\r0: 43 04 01 33 04 20\r1: 01 23 02 34 00 00 00\r43 01 07 00\r", 8)
        == "P0133;P0420;P0123;P0234;P0700", "dtc multi-frame ECU then single-frame ECU");
    CHECK(dtcs("43 00\r\r", 8) == "", "dtc 43 00 = no codes");
    CHECK(dtcs("NO DATA\r\r", 8) == "", "dtc NO DATA");
    CHECK(dtcs("SEARCHING...\r43 01 01 33\r", 8) == "P0133", "dtc SEARCHING... line");
    CHECK(dtcs("7F 03 78\r43 01 01 33\r", 8) == "P0133", "dtc response pending line");
    CHECK(dtcs("UNABLE TO CONNECT\r", 8) == "" && dtcs("BUS BUSY\r", 8) == "" && dtcs("CAN ERROR\r", 8) == ""
        && dtcs("STOPPED\r", 8) == "" && dtcs("?\r", 8) == "" && dtcs("BUS INIT: ...ERROR\r", 8) == "", "dtc adapter error lines");
    CHECK(dtcs("03\r\n43 01 01 33\r\n\r\n>", 8) == "P0133", "dtc echo, \\r\\n and prompt");
    CHECK(dtcs("43 01 01 33>", 8) == "P0133" && dtcs("430201330420", 8) == "P0133;P0420", "dtc prompt on line, no spaces");
    CHECK(dtcs("43 02 0a bc 4d ef", 8) == "P0ABC;C0DEF", "dtc lower-case hex");
    CHECK(dtcs("43 02 00 00 01 33", 8) == "P0133", "dtc code 0 skipped");
    CHECK(dtcs("43 01 01 33 04 20 00", 8) == "", "dtc padded single frame rejected");
    CHECK(dtcs("43 01 33 04 20 00 00", 8) == "", "dtc non-CAN reply without count byte rejected");
    CHECK(dtcs("43 01 01 33 00 00 00", 8) == "P0133", "dtc CAN single frame padded with 00 accepted");
    CHECK(dtcs("43 02 01 33 04 20 55\r", 8) == "P0133;P0420", "dtc CAN single frame padded with 55 accepted");
    CHECK(dtcs("0: 43 03 01 33 04 20\r1: 01 23 05 55 00 00 00\r", 8) == "P0133;P0420;P0123", "dtc count byte bounds multi-frame codes");
    CHECK(dtcs("43 03 01 33 04", 8) == "" && dtcs("43 02 01 3", 8) == "", "dtc truncated reply, no overread");
    CHECK(dtcs("0: 43 06 01 33 04 20\r1: 01 23 02 34 03 45 04\r2: 56 00\r", 2) == "P0133;P0420" && d[2] == 0xFFFF, "dtc never exceeds max");
    CHECK(dtcs("1: 01 33 04 20\r43 01 01 33", 8) == "P0133", "dtc orphan continuation frame ignored");
    CHECK(dtcs("00A\r0: 43 04 01 33 04 20\r43 00\r1: 01 23 02 34 00 00 00\r", 8) == "P0133;P0420;P0123;P0234",
        "dtc single-frame ECU between multi-frame lines");
    CHECK(dtcs("00E\r0: 43 05 01 33 04 20\r00A\r0: 43 04 07 00 07 01\r1: 01 23 02 34 03 45 00\r1: 07 02 07 03 00 00 00\r", 8)
        == "P0133;P0420;P0700;P0701", "dtc interleaved multi-frame ECUs keep first frames only");

    char q[256];
    int dropped = -1;
    const char* frame = "0:12345,12F:55,30:1250,95:P0133;P0420,A:45.123456,B:9.123456,C:100,D:50,E:180,10:123456,11:301126,92:1*5F";
    int ql = snprintf(q, sizeof(q), "/push?id=ABC&lat=1");
    ql = fcmAppendQuery(q, ql, sizeof(q), frame, strlen(frame), dropped);
    CHECK(std::string(q) == "/push?id=ABC&lat=1&io149=P0133%3BP0420&io146=1&io303=55&io48=1250"
        && ql == (int)strlen(q) && dropped == 0, "query alarm/DTC PIDs first, timestamp, GPS, GPS time/date skipped");
    ql = snprintf(q, 50, "/push?id=ABC");
    ql = fcmAppendQuery(q, ql, 50, frame, strlen(frame), dropped);
    CHECK(std::string(q) == "/push?id=ABC&io149=P0133%3BP0420&io146=1&io303=55" && ql == 49 && dropped == 1,
        "query keeps DTC, drops whole low-priority param on lack of room");
    const char* named = "F:7,12:9,20:0.1;-0.2;9.8,24:1250,81:-67,82:-55,104:40,105:90,10C:850,10D:62,111:15,12F:55";
    ql = fcmAppendQuery(q, 0, sizeof(q), named, strlen(named), dropped);
    CHECK(std::string(q) == "&sat=7&hdop=9&acceleration=0.1%3B-0.2%3B9.8&battery=12.5&rssi=-67&deviceTemp=-5.5"
        "&engineLoad=40&coolantTemp=90&rpm=850&obdSpeed=62&throttle=15&io303=55", "query Traccar Freematics names and scaling");
    const char* odd = "92:a b/c&d=e%,94:~x_y.z-";
    ql = fcmAppendQuery(q, 0, sizeof(q), odd, strlen(odd), dropped);
    CHECK(std::string(q) == "&io146=a%20b%2Fc%26d%3De%25&io148=~x_y.z-", "query percent-encodes all but unreserved");
    ql = fcmAppendQuery(q, 50, 35, frame, strlen(frame), dropped);
    CHECK(ql == 50, "query untouched when path already full");
    const char* nocs = "92:1,zz,:5,12345:1,93:1";
    ql = fcmAppendQuery(q, 0, sizeof(q), nocs, strlen(nocs), dropped);
    CHECK(std::string(q) == "&io146=1&io147=1", "query no checksum, malformed tokens skipped");

    if (failures == 0) {
        printf("\nALL FCM_ALARMS TESTS PASSED\n");
        return 0;
    }
    printf("\n%d FCM_ALARMS TESTS FAILED\n", failures);
    return 1;
}
