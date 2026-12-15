#define main program_main
#include "support.c"
#undef main
#include <assert.h>
#include <stddef.h>

struct Header {
    const void *descriptor;
    uint64_t bytes;
};
struct Roots {
    struct Frame frame;
    struct Header *slots[2];
};

_Static_assert(sizeof(struct Frame) == 16 && _Alignof(struct Frame) == 8, "frame");
_Static_assert(offsetof(struct Frame, previous) == 0 && offsetof(struct Frame, count) == 8, "link");
_Static_assert(offsetof(struct Roots, slots) == 16, "slots");
_Static_assert(sizeof(struct Header) == 16 && _Alignof(struct Header) == 8, "header");
_Static_assert(offsetof(struct Header, descriptor) == 0 && offsetof(struct Header, bytes) == 8, "bytes");

extern int32_t kr_alloc_v1(struct Context *, struct Frame *, uint64_t, uint64_t, uint64_t);
extern int32_t kr_collect_v1(struct Context *);
extern int32_t panic_entry(struct Context *, void *);

int32_t kr_main_v1(struct Context *ctx, void *out) {
    assert(ctx && !out);
    assert(kr_equal_v1(NULL, 0, NULL, 0));
    assert(kr_copy_v1(NULL, NULL, 0, NULL, 0) == 0);
    return kr_print_v1(ctx, NULL, 0, 0);
}

static int32_t check(struct Context *ctx, void *out) {
    struct Roots outer, inner;
    assert(ctx && !out);
    assert(kr_enter_v1(ctx, &outer.frame, 2) == 0);
    assert(!outer.frame.previous && outer.frame.count == 2);
    assert(!outer.slots[0] && !outer.slots[1]);
    assert(kr_alloc_v1(ctx, &outer.frame, 0, 8, 8) == 0);
    struct Header *saved = outer.slots[0];
    assert(saved && (uintptr_t)saved % 8 == 0);
    // Copy bytes for layout inspection without borrowing a Rust header.
    struct Header header;
    memcpy(&header, saved, sizeof header);
    assert(header.descriptor && header.bytes == 8);
    assert(kr_enter_v1(ctx, &inner.frame, 2) == 0);
    assert(inner.frame.previous == &outer.frame);
    assert(kr_leave_v1(ctx, &outer.frame) == 71);
    assert(kr_alloc_v1(ctx, &inner.frame, 0, 1, 3) == 71);
    assert(kr_alloc_v1(ctx, &inner.frame, 0, 1, 1) == 70);
    assert(!inner.slots[0] && outer.slots[0] == saved);
    assert(kr_leave_v1(ctx, &inner.frame) == 0);
    assert(!inner.frame.previous);
    assert(kr_leave_v1(ctx, &outer.frame) == 0);
    assert(!outer.slots[0]);
    assert(kr_collect_v1(ctx) == 0);
    // The entire budget must be available again. Never free a runtime pointer in C.
    assert(kr_enter_v1(ctx, &outer.frame, 2) == 0);
    assert(kr_alloc_v1(ctx, &outer.frame, 1, 8, 8) == 0);
    assert(kr_leave_v1(ctx, &outer.frame) == 0);
    assert(!outer.slots[1]);
    return 0;
}

int main(int argc, char **argv) {
    if (argc == 2 && strcmp(argv[1], "panic") == 0)
        return kr_runtime_v1(24, panic_entry);
    assert(program_main() == 0);
    for (int i = 0; i < 64; ++i)
        assert(kr_runtime_v1(24, check) == 0);
    return 0;
}
