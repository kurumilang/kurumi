#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef struct { int alive; } Object;
typedef struct Frame {
    struct Frame *prev;
    uint64_t count;
    Object *slots[7];
} Frame;
_Static_assert(sizeof(Frame) == 72 && offsetof(Frame, slots) == 16, "frame layout");

typedef struct {
    Frame *top;
    Object pool[9];
    unsigned issued, step, path, reclaimed;
} Context;

extern int32_t walk(Context *, uint64_t, uint64_t, uint64_t, Object *, Object *, Object **);

// Hand-derived snapshots, oldest frame first. Digits are allocation ordinals.
// The C caller is the first frame. Its final two slots receive the outer pair.
#define EMPTY "0000000"
#define OUTER "0012300"
#define MIDDLE "2345600"
#define LEAF "5678900"
#define PREFIX EMPTY OUTER MIDDLE
static const char *const descent[] = {
    EMPTY EMPTY, EMPTY "0010000", EMPTY "0012000", EMPTY OUTER,
    EMPTY OUTER "2300000", EMPTY OUTER "2340000", EMPTY OUTER "2345000",
    PREFIX, PREFIX "5600000", PREFIX "5670000", PREFIX "5678000", PREFIX LEAF
};
static const char *const ascent[][7] = {
    { PREFIX "5678000", EMPTY OUTER "2345687", EMPTY OUTER "2348000",
      EMPTY "0012384", EMPTY "0018000", "0000081", EMPTY },
    { PREFIX "5679000", EMPTY OUTER "2345697", EMPTY OUTER "2347000",
      EMPTY "0012374", EMPTY "0014000", "0000041", EMPTY },
    { PREFIX "5678000", PREFIX, EMPTY OUTER, EMPTY, EMPTY }
};

static void invalid(const char *reason) {
    fprintf(stderr, "invalid trace: %s\n", reason);
    exit(2);
}

void poll_roots(Context *ctx) {
    unsigned i = ctx->step++;
    if (i >= 19) invalid("extra poll");
    const char *expected = i < 12 ? descent[i] : ascent[ctx->path][i - 12];
    if (!expected) invalid("extra failure poll");

    Frame *frames[4];
    unsigned depth = 0;
    for (Frame *f = ctx->top; f; f = f->prev) {
        if (depth == 4 || f->count != 7) invalid("frame chain");
        frames[depth++] = f;
    }
    char actual[29] = {0};
    unsigned pos = 0, marked = 0;
    while (depth) {
        Frame *f = frames[--depth];
        for (unsigned j = 0; j < 7; ++j) {
            Object *p = f->slots[j];
            unsigned id = 0;
            if (p) {
                while (id < ctx->issued && p != &ctx->pool[id]) ++id;
                if (id == ctx->issued || !ctx->pool[id].alive) invalid("unknown or dead root");
                marked |= 1u << id;
                ++id;
            }
            actual[pos++] = '0' + id;
        }
    }

    // Only observed roots affect survival. Never reuse a tombstoned address.
    for (unsigned j = 0; j < ctx->issued; ++j) {
        if (ctx->pool[j].alive && !(marked & (1u << j))) {
            ctx->pool[j].alive = 0;
            ++ctx->reclaimed;
        }
    }
    if (strcmp(actual, expected)) {
        for (const char *p = expected; *p; ++p) {
            if (*p != '0' && !ctx->pool[*p - '1'].alive) {
                printf("poll=%u invalidated=%c\n", i + 1, *p);
                exit(42);
            }
        }
        printf("poll=%u expected=%s observed=%s\n", i + 1, expected, actual);
        exit(43);
    }
}

Object *allocate(Context *ctx) {
    poll_roots(ctx);
    if (ctx->issued >= 9) invalid("pool exhausted");
    Object *p = &ctx->pool[ctx->issued++];
    p->alive = 1;
    return p;
}

int main(void) {
    for (unsigned path = 0; path < 3; ++path) {
        Frame caller = {.count = 7};
        Context ctx = {.top = &caller, .path = path};
        int32_t status = walk(&ctx, 2, path == 1, path == 2, NULL, NULL, caller.slots + 5);
        if (ctx.top != &caller || status != (path == 2 ? 70 : 0)) invalid("return");
        poll_roots(&ctx);
        caller.slots[5] = caller.slots[6] = NULL;
        poll_roots(&ctx);
        if (ctx.step != (path == 2 ? 17 : 19) || ctx.reclaimed != 9) invalid("cleanup");
        printf("path=%u status=%d polls=%u reclaimed=%u\n", path, status, ctx.step, ctx.reclaimed);
    }
}
