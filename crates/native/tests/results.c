// Independent frame maps for the Result fixtures in aggregates.rs.
// Digits are allocation identities. Zero is a null slot, including inactive capacity.
#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

typedef struct Context Ctx;
typedef struct Frame {
    struct Frame *previous;
    uint64_t count;
} Frame;
extern int32_t kr_collect_v1(Ctx *);
extern int32_t __real_kr_enter_v1(Ctx *, Frame *, uint64_t);
extern int32_t __real_kr_leave_v1(Ctx *, Frame *);
extern int32_t __real_kr_detach_v1(Ctx *);
extern int32_t __real_kr_alloc_v1(Ctx *, Frame *, uint64_t, uint64_t, uint64_t);
extern int32_t __real_kr_words_v1(void *, const void *, uint64_t);
extern int32_t __real_kr_runtime_v1(uint64_t, int32_t (*)(Ctx *, void *));

static int mode, visits, allocations, detached, leaves, failed, staged;
static Frame *main_frame, *work;
static uintptr_t objects[10];
static void *previous_clear, *last_clear, *work_out, *gate_out;

static uint64_t word(const void *base, unsigned i) {
    uint64_t v;
    memcpy(&v, (const char *)base + 8 * i, sizeof v);
    return v;
}

static int matches(Frame *f, const char *ids) {
    assert(f);
    if (strlen(ids) != f->count) return 0;
    for (unsigned i = 0; i < f->count; ++i) {
        int id = ids[i] - '0';
        assert(id >= 0 && id <= allocations);
        if (word(f, i+2) != objects[id]) return 0;
    }
    return 1;
}

static void zero(void *range) {
    assert(range && !word(range, 0) && !word(range, 1));
}

int32_t __wrap_kr_words_v1(void *out, const void *src, uint64_t n) {
    assert(!detached);
    if (!src) {
        previous_clear = last_clear;
        last_clear = out;
    }
    // Observe the non-collecting Err transfer before either sibling is cleared.
    if (work && visits == 2 && src && out == (unsigned char *)work + sizeof(Frame)) {
        assert(!staged && n == 1 && matches(work, "003450000"));
        assert(src == (unsigned char *)work + sizeof(Frame) + 4 * 8);
        int32_t status = __real_kr_words_v1(out, src, n);
        assert(!status && matches(work, "503450000"));
        staged = 1;
        return status;
    }
    return __real_kr_words_v1(out, src, n);
}

static void unpublished(void) {
    zero(work_out);
    assert(matches(main_frame, visits == 1 ? "0000000000000" : "0012000000000"));
}

int32_t __wrap_kr_enter_v1(Ctx *ctx, Frame *f, uint64_t n) {
    assert(!detached);
    // main includes the projected p.a on the unselected Ok path.
    if (!main_frame && n) {
        assert(n == (mode == 36 ? 22u : 13u));
        main_frame = f;
    }
    if (n == 9) {
        ++visits;
        work = f;
        work_out = previous_clear;
        unpublished();
    }
    if (n == 5) {
        gate_out = previous_clear;
        zero(gate_out);
        unpublished();
        assert(matches(work, visits == 1 ? "001200000" : "003400000"));
    }
    assert(__real_kr_enter_v1(ctx, f, n) == 0);
    for (unsigned i = 0; i < n; ++i) assert(!word(f, i+2));
    assert(kr_collect_v1(ctx) == 0);
    return 0;
}

// x and y occupy slots 2 and 5. Force collection between tag changes.
static void alternating(Frame *f, uint64_t index) {
    static const unsigned destinations[] = {0,3,6,9,12,14,16,18};
    static const char *roots[] = {
        "0000000000000000000000", "0010000000000000000000",
        "0010020000000000000000", "0000020000000000000000",
        "0000000000000000000000", "0000000000000000000000",
        "0060000000000000000000", "0060070000000000000000"
    };
    assert(allocations < 8 && index == destinations[allocations]);
    assert(matches(f, roots[allocations]));
    if (allocations == 4) assert(!matches(f, roots[2]));
}

int32_t __wrap_kr_alloc_v1(Ctx *ctx, Frame *f, uint64_t index,
                           uint64_t bytes, uint64_t align) {
    assert(!detached && !word(f, index+2));
    if (mode == 36) {
        alternating(f, index);
    } else if (allocations < 4) {
        unpublished();
        assert(f == work && index == 2u + allocations % 2);
        assert(matches(work, allocations == 1 ? "001000000" :
                             allocations == 3 ? "003000000" : "000000000"));
    } else if (allocations == 4) {
        unpublished();
        assert(f->previous == work && index == 1 && matches(f, "00000"));
        assert(matches(work, "003400000") && !matches(work, "004300000"));
    } else {
        assert(allocations == 5 && f == main_frame && index == 6);
        assert(matches(f, "0050000000000"));
        assert(!matches(f, "0052000000000") && !matches(f, "0000000000000"));
    }
    assert(kr_collect_v1(ctx) == 0);
    ++allocations;
    if ((mode >= 25 && mode <= 30 && allocations == mode-24) ||
        (mode == 35 && allocations == 5)) {
        failed = 1;
        return 70;
    }
    assert(__real_kr_alloc_v1(ctx, f, index, bytes, align) == 0);
    objects[allocations] = word(f, index+2);
    assert(objects[allocations]);
    return 0;
}

int32_t __wrap_kr_leave_v1(Ctx *ctx, Frame *f) {
    assert(!detached);
    ++leaves;
    previous_clear = last_clear = NULL;
    if (f->count == 5) {
        unpublished();
        if (failed) {
            zero(gate_out);
            assert(matches(work, "003400000"));
            if (mode == 35) return 71;
        } else if (visits == 1) {
            zero(gate_out);
            assert(matches(work, "001200000") && matches(f,"00000"));
        } else {
            assert(word(gate_out,0) == 1 && word(gate_out,1) == 1);
            assert(matches(work, "003450000") && matches(f,"50000"));
            if (mode == 32) return 71;
            if (mode == 33) {
                uint64_t invalid = UINT64_C(0x100000001);
                memcpy(gate_out, &invalid, 8);
            }
        }
    } else if (f->count == 9) {
        if (failed) {
            unpublished();
        } else if (visits == 1) {
            zero(work_out);
            assert(matches(work,"120000000") && matches(main_frame,"1200000000000"));
            if (mode == 34) return 71;
        } else {
            assert(staged);
            assert(word(work_out,0) == 1 && word(work_out,1) == 1);
            assert(matches(work,"500000000") && matches(main_frame,"0012500000000"));
            if (mode == 31) return 71;
        }
        work = NULL;
    }
    return __real_kr_leave_v1(ctx,f);
}

int32_t __wrap_kr_detach_v1(Ctx *ctx) {
    assert(!detached && mode >= 31 && mode <= 35);
    unpublished();
    if (mode == 32 || mode == 35) {
        zero(gate_out);
        assert(matches(work,"003400000"));
    }
    assert(leaves == (mode == 31 ? 4 : mode == 34 ? 2 : 3));
    detached = 1;
    return __real_kr_detach_v1(ctx);
}

int32_t __wrap_kr_runtime_v1(uint64_t limit, int32_t (*entry)(Ctx *, void *)) {
    mode = atoi(getenv("MODE"));
    int32_t status = __real_kr_runtime_v1(limit,entry);
    assert(detached == (mode >= 31 && mode <= 35));
    if (mode == 24) assert(allocations == 6 && leaves == 6);
    if (mode == 36) assert(allocations == 8 && leaves == 2);
    if (mode >= 25 && mode <= 30) {
        static const int expected[] = {3,3,5,5,6,6};
        assert(failed && leaves == expected[mode-25]);
    }
    return status;
}
