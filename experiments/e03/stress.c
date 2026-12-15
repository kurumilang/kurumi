// Test-only linker interposition. Poll before allocation, after entry (caller
// still owns the arguments), and before removal, never in the return handoff.
#include <stdint.h>
#include <stdio.h>
#include <string.h>
struct Context;
struct Frame {
    struct Frame *previous;
    uint64_t count;
};
typedef struct Context Ctx;
typedef struct Frame Frame;
typedef int32_t (*Entry)(Ctx *, void *);
extern int32_t kr_collect_v1(Ctx *);
extern int32_t __real_kr_runtime_v1(uint64_t, Entry);
extern int32_t __real_kr_enter_v1(Ctx *, Frame *, uint64_t);
extern int32_t __real_kr_leave_v1(Ctx *, Frame *);
extern int32_t __real_kr_alloc_v1(Ctx *, Frame *, uint64_t, uint64_t, uint64_t);

int32_t __wrap_kr_runtime_v1(uint64_t limit, Entry entry) {
    (void)limit;
    return __real_kr_runtime_v1(BUDGET, entry);
}

int32_t __wrap_kr_enter_v1(Ctx *ctx, Frame *f, uint64_t count) {
    int32_t status = __real_kr_enter_v1(ctx, f, count);
    return status ? status : kr_collect_v1(ctx);
}

int32_t __wrap_kr_leave_v1(Ctx *ctx, Frame *f) {
    if (kr_collect_v1(ctx)) return 71;
    return __real_kr_leave_v1(ctx, f);
}

static void *slot(Frame *f, uint64_t i) {
    void *p;
    memcpy(&p, (unsigned char *)f + sizeof(Frame) + i * sizeof p, sizeof p);
    return p;
}

int32_t __wrap_kr_alloc_v1(Ctx *ctx, Frame *f, uint64_t index,
                           uint64_t bytes, uint64_t align) {
    if (index >= f->count || slot(f, index)) return 71;
    unsigned live = 0;
    for (Frame *p = f; p; p = p->previous)
        for (uint64_t i = 0; i < p->count; ++i)
            live += slot(p, i) != NULL;
    fprintf(stderr, "%u ", live);
    if (kr_collect_v1(ctx)) return 71;
    int32_t status = __real_kr_alloc_v1(ctx, f, index, bytes, align);
    if ((slot(f, index) == NULL) != (status != 0)) return 71;
    return status;
}
