#include <stdio.h>
#include <string.h>
#include <unistd.h>
typedef void (*Reply)(void *, const unsigned char *, size_t);
static void record(const char *what, const unsigned char *a, size_t n) {
  char p[64]; snprintf(p, sizeof p, "/tmp/e2e/log-%d", getpid());
  FILE *f = fopen(p, "a"); if (!f) return;
  fprintf(f, "%s %.*s\n", what, (int)n, a ? (const char *)a : ""); fclose(f);
}
static void say(Reply r, void *s, const char *t) { r(s, (const unsigned char *)t, strlen(t)); }
int sunbird_native_init(const void *api) { return 0; }
void sunbird_native_unload(void) {}
void sws_start(const unsigned char *a, size_t n, Reply r, void *s) { record("start", a, n); say(r, s, "{\"error\":null}"); }
void sws_activity(const unsigned char *a, size_t n, Reply r, void *s) { record("activity", a, n); say(r, s, "null"); }
void sws_poll(const unsigned char *a, size_t n, Reply r, void *s) {
  static char out[8192]; char p[64], ev[4096] = "[]";
  snprintf(p, sizeof p, "/tmp/e2e/events-%d", getpid());
  FILE *f = fopen(p, "r");
  if (f) { size_t k = fread(ev, 1, sizeof ev - 1, f); ev[k] = 0; fclose(f); unlink(p); }
  snprintf(out, sizeof out, "{\"events\":%s,\"discord\":\"connected\",\"media\":{\"seq\":0,\"titles\":[]}}", ev);
  say(r, s, out);
}
