#ifndef FCM_ALARMS_H
#define FCM_ALARMS_H

#include <ctype.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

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

inline int fcmHex(char c)
{
  return c <= '9' ? c - '0' : (c | 32) - 'a' + 10;
}

inline void fcmAddDtc(uint16_t code, uint16_t* codes, int& n)
{
  bool dup = !code;
  for (int i = 0; i < n; i++) dup |= codes[i] == code;
  if (!dup) codes[n++] = code;
}

// CAN mode 03 reply, headers off: "43 <count> <code pairs>" per ECU, multi-frame as "0: ..", "1: .." lines.
// Unprefixed lines count only when their length matches the count byte, or 7 bytes with padding (00/55/AA/CC) after the codes.
// Once two ECUs' multi-frame replies interleave (a "0:" while one is incomplete) only first frames are decoded.
inline int fcmParseDtcs(const char* s, uint16_t* codes, int max)
{
  int n = 0, pos = -1, left = 0;
  bool mixed = false;
  uint16_t code = 0;
  while (*s && n < max) {
    const char* e = s;
    while (*e && *e != '\r' && *e != '\n' && *e != '>') e++;
    const char* p = s;
    while (p < e && *p == ' ') p++;
    const char* colon = (const char*)memchr(p, ':', e - p);
    int frame = -1;
    if (colon && colon > p) {
      frame = 0;
      for (const char* q = p; q < colon && frame >= 0; q++) frame = isxdigit((unsigned char)*q) ? frame * 16 + fcmHex(*q) : -2;
      p = colon + 1;
    }
    uint8_t b[8];
    int m = 0;
    for (const char* q = p; q < e && m >= 0; q++) {
      if (*q == ' ') continue;
      if (m == (int)sizeof(b) || !isxdigit((unsigned char)q[0]) || !isxdigit((unsigned char)q[1])) {
        m = -1;
      } else {
        b[m++] = fcmHex(q[0]) * 16 + fcmHex(q[1]);
        q++;
      }
    }
    if (frame == -1 && m >= 2 && b[0] == 0x43 && 2 + 2 * b[1] <= m) {
      int end = 2 + 2 * b[1];
      bool ok = m == end || m == 7;
      for (int i = end; i < m; i++) ok &= b[i] == 0x00 || b[i] == 0x55 || b[i] == 0xAA || b[i] == 0xCC;
      for (int i = 2; ok && i < end && n < max; i += 2) fcmAddDtc((b[i] << 8) | b[i + 1], codes, n);
    } else if (frame == 0 || (frame > 0 && !mixed)) {
      if (frame == 0) {
        mixed |= left > 0;
        left = 0;
        pos = 0;
      }
      if (m <= 0) pos = -1;
      for (int i = 0; i < m && pos >= 0 && n < max; i++) {
        if (pos == 0 && b[i] != 0x43) {
          pos = -1;
        } else if (pos == 1) {
          left = b[i];
        } else if (pos > 1 && !left) {
          pos = -1;
        } else if (pos > 1 && pos % 2 == 0) {
          code = b[i] << 8;
        } else if (pos > 1) {
          fcmAddDtc(code | b[i], codes, n);
          left--;
        }
        if (pos >= 0) pos++;
      }
    }
    s = *e ? e + 1 : e;
  }
  return n;
}

// Serialized CStorage frame ("HEXPID:value,...*CS") to query params, whole params only, PIDs 0x92-0x95 first.
// PIDs Traccar's Freematics decoder names get its name and scaling, the rest go out as "&io<decimal PID>=<value>".
// Skips the timestamp (PID 0), the GPS PIDs 0xA-0xE sent as named params and GPS time/date (0x10, 0x11).
inline int fcmAppendQuery(char* out, int len, int size, const char* buf, int bufLen, int& dropped)
{
  static const struct { uint16_t pid; const char* name; int div; } names[] = {
    {0xF, "sat", 1}, {0x12, "hdop", 1}, {0x20, "acceleration", 1}, {0x24, "battery", 100}, {0x81, "rssi", 1},
    {0x82, "deviceTemp", 10}, {0x104, "engineLoad", 1}, {0x105, "coolantTemp", 1}, {0x10C, "rpm", 1},
    {0x10D, "obdSpeed", 1}, {0x111, "throttle", 1},
  };
  dropped = 0;
  if (len < 0 || len >= size) return len;
  int end = bufLen;
  for (int i = 0; i < bufLen; i++) if (buf[i] == '*') end = i;
  for (int pass = 0; pass < 2; pass++) {
    for (int i = 0; i < end; i++) {
      int t = i, j = i, pid = 0;
      while (t < end && buf[t] != ',') t++;
      while (j < t && j - i < 4 && isxdigit((unsigned char)buf[j])) pid = pid * 16 + fcmHex(buf[j++]);
      bool ok = j > i && j < t && buf[j] == ':' && pid && (pid < 0xA || pid > 0xE) && pid != 0x10 && pid != 0x11
        && (pid >= 0x92 && pid <= 0x95) == !pass;
      const char* name = 0;
      int div = 1;
      for (const auto& nm : names) {
        if (nm.pid == pid) {
          name = nm.name;
          div = nm.div;
        }
      }
      const char* v = buf + j + 1;
      int vl = t - j - 1;
      char num[16];
      if (ok && div > 1) {
        ok = vl > 0 && vl < (int)sizeof(num);
        if (ok) {
          memcpy(num, v, vl);
          num[vl] = 0;
          char* e;
          long x = strtol(num, &e, 10);
          ok = !*e;
          vl = snprintf(num, sizeof(num), "%g", (double)x / div);
          v = num;
        }
      }
      if (ok) {
        int k = len + (name ? snprintf(out + len, size - len, "&%s=", name) : snprintf(out + len, size - len, "&io%d=", pid));
        bool fit = k < size;
        for (int c = 0; fit && c < vl; c++) {
          unsigned char ch = v[c];
          bool plain = isalnum(ch) || ch == '-' || ch == '.' || ch == '_' || ch == '~';
          if (k + (plain ? 1 : 3) >= size) {
            fit = false;
          } else if (plain) {
            out[k++] = ch;
          } else {
            out[k++] = '%';
            out[k++] = "0123456789ABCDEF"[ch >> 4];
            out[k++] = "0123456789ABCDEF"[ch & 15];
          }
        }
        if (fit) len = k;
        else dropped++;
        out[len] = 0;
      }
      i = t;
    }
  }
  return len;
}

#endif
