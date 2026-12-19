#include <inttypes.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

struct Context;
struct Frame {
    struct Frame *previous;
    uint64_t count;
};

extern int32_t kr_enter_v1(struct Context *, struct Frame *, uint64_t);
extern int32_t kr_leave_v1(struct Context *, struct Frame *);
extern int32_t kr_runtime_v1(uint64_t limit, int32_t (*entry)(struct Context *, void *));

extern int32_t kr_detach_v1(struct Context *);

int32_t kr_fatal_v1(struct Context *ctx) {
    if (kr_detach_v1(ctx) != 0) abort();
    return 71;
}

// Disjoint, nonempty ranges of at most 256 initialized words. A null
// source requests zero initialization. This leaf never polls or allocates.
int32_t kr_words_v1(void *out, const void *source, uint64_t words) {
    if (source) memcpy(out, source, words * 8);
    else memset(out, 0, words * 8);
    return 0;
}

extern int32_t kr_main_v1(struct Context *, void *);

extern const unsigned char kr_sources_v1[] __attribute__((weak));

int32_t kr_fail_v1(struct Context *ctx, int64_t kind, uint64_t offset) {
    (void)ctx;
    const char *message = kind == 1 ? "integer overflow" :
                          kind == 2 ? "zero divisor" :
                          kind == 4 ? "heap exhausted" :
                          kind == 5 ? "invalid allocation" : "output failed";
    const unsigned char *record = kr_sources_v1;
    if (record) {
        for (;;) {
            uint64_t base;
            memcpy(&base, record, sizeof base);
            const char *path = (const char *)(record + sizeof base);
            if (base <= offset) {
                fprintf(stderr, "runtime error at %s:byte %" PRIu64 ": %s\n", path, offset - base, message);
                return 70;
            }
            record += sizeof base + strlen(path) + 1;
        }
    }
    fprintf(stderr, "runtime error at byte %" PRIu64 ": %s\n", offset, message);
    return 70;
}

int32_t kr_print_v1(struct Context *ctx, const unsigned char *bytes,
                    uint64_t length, uint64_t offset) {
    if ((length && fwrite(bytes, 1, length, stdout) != length) ||
        fputc('\n', stdout) == EOF || fflush(stdout) == EOF)
        return kr_fail_v1(ctx, 3, offset);
    return 0;
}

// The output is a fresh byte allocation of exactly n + m bytes. No
// allocation or callback may occur between reservation and this copy.
int32_t kr_copy_v1(unsigned char *out, const unsigned char *a, uint64_t n,
                   const unsigned char *b, uint64_t m) {
    if (n) memcpy(out, a, n);
    if (m) memcpy(out + n, b, m);
    return 0;
}

int32_t kr_equal_v1(const unsigned char *a, uint64_t n,
                    const unsigned char *b, uint64_t m) {
    return n == m && (n == 0 || memcmp(a, b, n) == 0);
}

static int32_t run(struct Context *ctx, void *out) {
    struct Frame frame;
    int32_t status = kr_enter_v1(ctx, &frame, 0);
    if (status != 0) return kr_fatal_v1(ctx);
    status = kr_main_v1(ctx, out);
    if (status == 71) return status;
    int32_t cleanup = kr_leave_v1(ctx, &frame);
    return cleanup == 0 ? status : kr_fatal_v1(ctx);
}

int main(void) {
    if (signal(SIGPIPE, SIG_IGN) == SIG_ERR) return 71;
    int32_t status = kr_runtime_v1(UINT64_C(64) * 1024 * 1024, run);
    if (status == 71) fputs("fatal runtime invariant failure\n", stderr);
    return status;
}
