#include <inttypes.h>
#include <signal.h>
#include <stdio.h>
#include <string.h>

struct Context {
    FILE *out;
};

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
    if (fwrite(bytes, 1, length, ctx->out) != length ||
        fputc('\n', ctx->out) == EOF || fflush(ctx->out) == EOF)
        return kr_fail_v1(ctx, 3, offset);
    return 0;
}

int32_t kr_equal_v1(const unsigned char *a, uint64_t n,
                    const unsigned char *b, uint64_t m) {
    return n == m && memcmp(a, b, n) == 0;
}

int main(void) {
    struct Context ctx = { stdout };
    if (signal(SIGPIPE, SIG_IGN) == SIG_ERR) return 71;
    return kr_main_v1(&ctx, NULL);
}
