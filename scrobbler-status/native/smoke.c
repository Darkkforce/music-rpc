// SPDX-License-Identifier: EUPL-1.2
// Loads the DLL as Sunbird would, with a fake discord-ipc-0 in place of Discord.
// x86_64-w64-mingw32-gcc smoke.c -o smoke.exe -lws2_32 ; smoke.exe sunbird_scrobbler_native.dll
#include <winsock2.h>
#include <windows.h>
#include <stdio.h>
#include <string.h>

typedef void (*Reply)(void *, const unsigned char *, size_t);
typedef void (*Call)(const unsigned char *, size_t, Reply, void *);
static char out[8192];
static void reply(void *slot, const unsigned char *b, size_t n) { memcpy(out, b, n); out[n] = 0; }
static void call(HMODULE dll, const char *name, const char *arg) {
  ((Call)GetProcAddress(dll, name))((const unsigned char *)arg, strlen(arg), reply, NULL);
}
static int failed;
static void check(int ok, const char *what) { printf("%s %s\n", ok ? "ok  " : "FAIL", what); failed |= !ok; }

static HANDLE pipe;
static int frame(unsigned *op, char *body) {
  unsigned head[2]; DWORD n;
  if (!ReadFile(pipe, head, 8, &n, NULL) || n != 8 || !ReadFile(pipe, body, head[1], &n, NULL)) return 0;
  body[n] = 0; *op = head[0]; return 1;
}
static void answer(const char *body) {
  unsigned head[2] = {1, (unsigned)strlen(body)}; DWORD n;
  WriteFile(pipe, head, 8, &n, NULL); WriteFile(pipe, body, head[1], &n, NULL);
}
static char seen[3][4096]; static unsigned ops[3]; static volatile int frames;
static DWORD WINAPI discord(void *x) {
  ConnectNamedPipe(pipe, NULL);
  while (frames < 3 && frame(&ops[frames], seen[frames])) {
    if (frames < 2) answer("{\"evt\":\"READY\"}");
    frames++;
  }
  return 0;
}
static int http(const char *origin, const char *body) {
  SOCKET s = socket(AF_INET, SOCK_STREAM, 0);
  struct sockaddr_in a = {.sin_family = AF_INET, .sin_port = htons(5757), .sin_addr.s_addr = inet_addr("127.0.0.1")};
  if (connect(s, (void *)&a, sizeof a)) { closesocket(s); return 0; }
  char req[1024], res[256] = {0};
  sprintf(req, "POST / HTTP/1.1\r\nHost: 127.0.0.1:5757\r\nOrigin: %s\r\nContent-Length: %zu\r\n\r\n%s", origin, strlen(body), body);
  send(s, req, strlen(req), 0); recv(s, res, sizeof res - 1, 0); closesocket(s);
  int code = 0; sscanf(res, "HTTP/1.1 %d", &code); return code;
}
int main(int argc, char **argv) {
  WSADATA w; WSAStartup(MAKEWORD(2, 2), &w);
  pipe = CreateNamedPipeA("\\\\.\\pipe\\discord-ipc-0", PIPE_ACCESS_DUPLEX, PIPE_TYPE_BYTE | PIPE_WAIT, 1, 65536, 65536, 0, NULL);
  CreateThread(NULL, 0, discord, NULL, 0, NULL);
  HMODULE dll = LoadLibraryA(argv[1]);
  if (!dll) { printf("FAIL load %lu\n", GetLastError()); return 1; }
  int (*init)(void *) = (void *)GetProcAddress(dll, "sunbird_native_init");
  void (*unload)(void) = (void *)GetProcAddress(dll, "sunbird_native_unload");
  for (int round = 0; round < 2; round++) {
    check(init(NULL) == 0, "init");
    call(dll, "sws_start", "{\"port\":5757}"); check(!!strstr(out, "\"error\":null"), "start");
    check(http("chrome-extension://abc", "hello") == 200, "extension accepted");
    check(http("https://example.com", "x") == 403, "web page refused");
    call(dll, "sws_poll", "null"); check(!!strstr(out, "\"events\":[\"hello\"]"), "poll returns the body");
    if (round == 0) {
      call(dll, "sws_activity", "{\"client_id\":\"123456789012345678\",\"activity\":{\"type\":2,\"details\":\"Song\"}}");
      for (int i = 0; i < 100 && frames < 2; i++) Sleep(50);
      check(frames == 2 && ops[0] == 0 && strstr(seen[0], "123456789012345678"), "handshake");
      check(strstr(seen[1], "SET_ACTIVITY") && strstr(seen[1], "Song"), "activity set");
      Sleep(2500); /* lets the media thread run once */
      call(dll, "sws_poll", "null"); printf("     %s\n", out); check(!!strstr(out, "connected"), "reports connected");
    }
    unload();
    if (round == 0) {
      for (int i = 0; i < 100 && frames < 3; i++) Sleep(50);
      check(frames == 3 && strstr(seen[2], "\"activity\":null"), "unload clears the activity");
    }
    check(http("chrome-extension://abc", "x") == 0, "unload frees the port");
  }
  return failed;
}
