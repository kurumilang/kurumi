#include <inttypes.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>

struct Context;
struct Frame {
    struct Frame *previous;
    uint64_t count;
};

extern int32_t kr_enter_v1(struct Context *, struct Frame *, uint64_t);
extern int32_t kr_leave_v1(struct Context *, struct Frame *);
extern int32_t kr_runtime_v1(uint64_t limit, int32_t (*entry)(struct Context *, void *));

extern int32_t kr_main_v1(struct Context *, void *);

int32_t kr_fail_v1(struct Context *ctx, int64_t kind, uint64_t offset) {
    (void)ctx;
    const char *message = kind == 1 ? "integer overflow" :
                          kind == 2 ? "zero divisor" : "output failed";
    fprintf(stderr, "runtime error at byte %" PRIu64 ": %s\n", offset, message);
    return 70;
}

int32_t kr_print_v1(struct Context *ctx, const unsigned char *bytes,
                    uint64_t length, uint64_t offset) {
    if (fwrite(bytes, 1, length, stdout) != length ||
        fputc('\n', stdout) == EOF || fflush(stdout) == EOF)
        return kr_fail_v1(ctx, 3, offset);
    return 0;
}

int32_t kr_equal_v1(const unsigned char *a, uint64_t n,
                    const unsigned char *b, uint64_t m) {
    return n == m && memcmp(a, b, n) == 0;
}

static int32_t run(struct Context *ctx, void *out) {
    struct Frame frame;
    int32_t status = kr_enter_v1(ctx, &frame, 0);
    if (status != 0) return status;
    status = kr_main_v1(ctx, out);
    int32_t cleanup = kr_leave_v1(ctx, &frame);
    return cleanup == 0 ? status : cleanup;
}

int main(void) {
    if (signal(SIGPIPE, SIG_IGN) == SIG_ERR) return 71;
    int32_t status = kr_runtime_v1(UINT64_C(64) * 1024 * 1024, run);
    if (status == 71) fputs("fatal runtime invariant failure\n", stderr);
    return status;
}
