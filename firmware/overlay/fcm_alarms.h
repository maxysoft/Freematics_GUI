#ifndef FCM_ALARMS_H
#define FCM_ALARMS_H

#include <stdint.h>
#include <stdio.h>

#define PID_LOW_BATTERY 0x93
#define PID_TOW 0x94
#define PID_DTC 0x95

inline bool fcmBelow(float v, float thr)
{
  return thr > 0 && v > 0 && v < thr;
}

// since = start of the current streak, 0 = no streak.
inline bool fcmHeld(bool cond, uint32_t now, uint32_t& since, uint32_t ms)
{
  if (!cond) {
    since = 0;
    return false;
  }
  if (!since) since = now ? now : 1;
  return now - since >= ms;
}

inline bool fcmLowBattery(float v, float thr, uint32_t now, uint32_t& since)
{
  return fcmHeld(fcmBelow(v, thr), now, since, 30000);
}

struct FcmTow { uint32_t start, last; bool on; };

// Hits (accelerometer sample over threshold, GPS speed over tow_kph) less than 10 s apart form one streak.
inline void fcmTowHit(FcmTow& t, uint32_t now)
{
  if (!t.on || now - t.last > 10000) {
    t.on = true;
    t.start = now;
  }
  t.last = now;
}

inline bool fcmTowActive(FcmTow& t, bool candidate, uint32_t now, int sec)
{
  if (!candidate) t.on = false;
  return t.on && sec > 0 && now - t.last <= 10000 && t.last - t.start >= sec * 1000UL;
}

// rpmOn: -1 = no fresh RPM reading, else RPM > 0. One read at engine on, one at the first RPM 0 after it.
inline bool fcmDtcDue(int rpmOn, bool charging, bool& onDone, bool& offDone)
{
  if (rpmOn < 0 || offDone) return false;
  if (!onDone) return onDone = rpmOn > 0 || charging;
  return offDone = rpmOn == 0;
}

// The first heartbeat below the cut-off still goes out; later ones are skipped until the voltage recovers.
inline bool fcmCutOffSkip(bool below, bool& wasBelow)
{
  bool skip = below && wasBelow;
  wasBelow = below;
  return skip;
}

inline float fcmMotion2(const float acc[3], const float bias[3])
{
  float m = 0;
  for (int i = 0; i < 3; i++) m += (acc[i] - bias[i]) * (acc[i] - bias[i]);
  return m;
}

inline int fcmFormatDtcs(const uint16_t* codes, int n, char* out, int size)
{
  int len = 0;
  out[0] = 0;
  for (int i = 0; i < n; i++) {
    int w = snprintf(out + len, size - len, "%s%c%04X", i ? ";" : "", "PCBU"[codes[i] >> 14], codes[i] & 0x3FFF);
    if (w < 0 || len + w >= size) {
      out[len] = 0;
      break;
    }
    len += w;
  }
  return len;
}

#endif
