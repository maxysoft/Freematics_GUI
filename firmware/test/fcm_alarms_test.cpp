#include <cstdio>
#include <cstring>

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

    if (failures == 0) {
        printf("\nALL FCM_ALARMS TESTS PASSED\n");
        return 0;
    }
    printf("\n%d FCM_ALARMS TESTS FAILED\n", failures);
    return 1;
}
