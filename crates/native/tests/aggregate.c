// Independent slot identities for the program in aggregates.rs. No polls
// between publication and leave. Observe that transfer through the caller.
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

static Frame *caller;
// Store identities as integers so negative controls can name reclaimed objects.
static uintptr_t objects[9];
static void *last_scalar_zero, *scalar_output;
static unsigned visits, allocations, leaves;
static int mode, detached;
static void *item_scalars;
static uint64_t word(const void *p) {
    uint64_t value;
    memcpy(&value, p, sizeof value);
    return value;
}

// Remember the caller's single scalar output word from its pre-call clear.
// The other pre-call clear spans two managed words in the Pair fixture.
extern int32_t __real_kr_words_v1(void *, const void *, uint64_t);
int32_t __wrap_kr_words_v1(void *out, const void *src, uint64_t n) {
    assert(!detached && out && n);
    // Both Item ranges are two words. The first zeroed range in visit
    // is the scalar output. Capture it before the second clear.
    if (mode >= 15 && !src && n == 2) last_scalar_zero = out;
    if (mode >= 13 && !src && n == 2 && !item_scalars) item_scalars = out;
    if (mode < 15 && !src && n == 1) last_scalar_zero = out;
    return __real_kr_words_v1(out, src, n);
}


typedef int32_t (*Entry)(Ctx *, void *);
extern int32_t __real_kr_runtime_v1(uint64_t, Entry);

int32_t __wrap_kr_runtime_v1(uint64_t limit, Entry entry) {
    mode = atoi(getenv("MODE"));
    int32_t status = __real_kr_runtime_v1(limit, entry);
    assert(detached == ((mode >= 5 && mode <= 8) || (mode >= 10 && mode <= 12) || mode == 14 || mode >= 22));
    if (detached) assert(status == 71);
    if (mode == 10) assert(!leaves && !allocations);
    if (mode == 11) assert(leaves == 3 && allocations == 4);
    if (mode == 12) assert(leaves == 2 && allocations == 1);
    if (mode == 14) assert(visits == 1 && allocations == 8 && leaves == 1);
    if (mode == 13) assert(visits == 2 && allocations == 8 && leaves == 5);
    if (mode == 15) assert(allocations == 6 && visits == 4 && leaves == 6);
    if (mode >= 16 && mode <= 21) assert(allocations == (unsigned)(mode - 15) && leaves == visits + 2);
    if (mode == 9) assert(leaves == 5 && allocations == 3);
    return status;
}

static void *slot(Frame *f, size_t i) {
    assert(i < f->count);
    void *p;
    memcpy(&p, (unsigned char *)f + sizeof *f + i * sizeof p, sizeof p);
    return p;
}

static int matches(Frame *f, const char *ids) {
    if (strlen(ids) != f->count) return 0;
    for (size_t i = 0; i < f->count; ++i) {
        unsigned id = ids[i] - '0';
        assert(id <= allocations);
        if ((uintptr_t)slot(f, i) != objects[id]) return 0;
    }
    return 1;
}

// choose(true) and choose(false) have the same join, but only a or b
// survives to the allocation in the selected arm. Object IDs restart per call.
static void check_join(Frame *f, uint64_t index) {
    static const unsigned destinations[] = {0, 2, 4, 6, 10, 11, 12, 17};
    assert(allocations < 8 && matches(caller, "000000"));
    unsigned dest = destinations[allocations];
    if (allocations == 3 && visits == 2) dest = 8;
    assert(index == dest);
    char ids[] = "0000000000000000000";
    if (allocations == 1 || allocations == 2) ids[1] = '1';
    if (allocations == 2) ids[3] = '2';
    if (allocations == 3) ids[visits == 1 ? 1 : 3] = visits == 1 ? '1' : '2';
    if (allocations >= 4 && allocations <= 6) ids[5] = visits == 1 ? '1' : '2';
    if (allocations == 5 || allocations == 6) ids[10] = '5';
    if (allocations == 6) ids[11] = '6';
    if (allocations == 7) {
        ids[15] = '7';
        ids[16] = '5';
        // The fifth allocation (other) precedes the seventh (value).
    }
    assert(matches(f, ids));
}

int32_t __wrap_kr_enter_v1(Ctx *ctx, Frame *f, uint64_t count) {
    assert(!detached);
    if (mode >= 15) {
        if (count == 14) caller = f;
        else if (count) {
            assert(count == (visits ? 5u : 6u));
            ++visits;
            scalar_output = last_scalar_zero;
            assert(scalar_output && !word(scalar_output) && !word((char *)scalar_output + 8));
            assert(matches(caller, visits == 2 ? "03000000000000" : "00000000000000"));
        }
    } else if (mode >= 13 && count == 6) {
        item_scalars = NULL;
        caller = f;
        ++visits;
        allocations = 0;
    }
    if (mode >= 13 && count == 19) {
        assert(matches(caller, "000000"));
        assert(item_scalars && !word(item_scalars) && !word((char *)item_scalars + 8));
    }
    if (mode == 10 && !count) return 71;
    if (count == 14 || count == 12) caller = f;
    if (count == 8) {
        scalar_output = last_scalar_zero;
        assert(scalar_output && !word(scalar_output));
        assert(matches(caller, "00000121300000"));
        assert(!matches(caller, "00000211300000")); // swapped
        assert(!matches(caller, "00000120300000")); // missing
        assert(!matches(caller, "00000121310000")); // stale output
        if (mode == 6) return 71;
    }
    assert(__real_kr_enter_v1(ctx, f, count) == 0);
    for (uint64_t i = 0; i < count; ++i) assert(!slot(f, i));
    assert(kr_collect_v1(ctx) == 0);
    return 0;
}

int32_t __wrap_kr_alloc_v1(Ctx *ctx, Frame *f, uint64_t index,
                           uint64_t bytes, uint64_t align) {
    assert(!detached && allocations < (mode >= 13 ? 8u : 4u) && !slot(f, index));
    const char *expected[] = {"00000000000000","01000000000000",
                              "00000121000000","12100000"};
    if (mode >= 15) {
        static const unsigned dest[] = {0,1,2,3,8,12};
        static const char *roots[] = {
            "000000", "100000", "120000",
            "03000000000000", "00000000000000", "00000000000000"
        };
        assert(allocations < 6 && index == dest[allocations]);
        assert(matches(f, roots[allocations]));
        if (allocations < 3) assert(matches(caller, "00000000000000"));
        if (allocations == 2) assert(!matches(f, "210000"));
        if (allocations == 3) assert(!matches(f, "00000000000000"));
        if (allocations >= 4) assert(!matches(f, "03000000000000"));
    } else if (mode >= 13) {
        check_join(f, index);
    } else if (mode == 9 && allocations == 2) {
        assert(matches(f, "1000000"));
        assert(matches(f->previous, "1100000"));
        assert(matches(f->previous->previous, "1100000"));
        assert(matches(caller, "000001211000"));
    } else if (mode == 9) {
        assert(matches(f, allocations ? "010000000000" : "000000000000"));
    } else {
        assert(matches(f, expected[allocations]));
    }
    if (mode < 13 && allocations == 3) assert(matches(caller, "00000121300000"));
    assert(kr_collect_v1(ctx) == 0);
    ++allocations;
    if (mode >= 16 && mode <= 21 && allocations == (unsigned)(mode - 15)) return 70;
    if (mode == 12 && allocations == 1) return 70;
    if (mode == (int)allocations || (mode == 7 && allocations == 4)) return 70;
    if (mode == 8 && allocations == 4) return 71;
    assert(__real_kr_alloc_v1(ctx, f, index, bytes, align) == 0);
    objects[allocations] = (uintptr_t)slot(f, index);
    assert(objects[allocations]);
    return 0;
}

int32_t __wrap_kr_leave_v1(Ctx *ctx, Frame *f) {
    assert(!detached);
    ++leaves;
    if (mode >= 15) {
        if (f->count == 6 && allocations <= 3 && mode >= 16 && mode <= 18) {
            assert(!word(scalar_output) && !word((char *)scalar_output + 8));
            assert(matches(caller, "00000000000000"));
        } else if (f->count == 6 || f->count == 5) {
            static const char *outputs[] = {
                "30000000000000", "03300000000000", "00000000000000", "00000000000000"
            };
            assert(matches(caller, outputs[visits - 1]));
            assert(matches(f, visits == 1 ? "000030" : visits == 2 ? "00030" : "00000"));
            assert(word(scalar_output) == (uint64_t)(visits < 4));
            assert(word((char *)scalar_output + 8) == (uint64_t)(visits < 3));
            if (mode == 22 && visits == 2) return 71;
            // Corrupt a full-width tag in the caller before the next match.
            if (mode == 23 && visits == 1) {
                uint64_t invalid = UINT64_C(0x100000001);
                memcpy(scalar_output, &invalid, sizeof invalid);
            }
        }
        return __real_kr_leave_v1(ctx, f);
    }
    if (mode >= 13 && f->count == 19) {
        assert(allocations == 8 && matches(f, "0000000000000007500"));
        assert(matches(caller, "750000"));
        assert(word(item_scalars) == (uint64_t)(visits == 1));
        assert(word((char *)item_scalars + 8) == UINT64_C(0x7fffffffe000));
        if (mode == 14) return 71;
    }
    if (mode == 13 && f->count == 6) assert(matches(f, "000000"));
    if (mode == 9 && f->count == 7) {
        assert(matches(f, leaves == 1 ? "0001300" : "0000013"));
        if (leaves == 3) assert(matches(caller, "000001211130"));
        else assert(matches(f->previous, "1100013"));
    }
    if (f->count == 8) {
        if (mode == 4 || mode == 7) {
            assert(!word(scalar_output));
            assert(matches(caller, "00000121300000"));
        } else {
            assert(word(scalar_output) == 42);
            assert(matches(f, "00000014"));
            assert(matches(caller, "00000121314000"));
        }
        if (mode == 5 || mode == 7) return 71;
    }
    if (!f->count && (mode == 11 || mode == 12)) return 71;
    if (!f->count && mode != 9 && mode != 13) {
        assert(leaves == (allocations < 4 ? 2u : 3u));
        if (!mode) assert(allocations == 4);
    }
    return __real_kr_leave_v1(ctx, f);
}

int32_t __wrap_kr_detach_v1(Ctx *ctx) {
    assert(!detached);
    if (mode >= 22) {
        assert(visits == 2 && leaves == (mode == 22 ? 2u : 1u));
        assert(matches(caller, "03000000000000"));
        assert(!word(scalar_output) && !word((char *)scalar_output + 8));
    }
    if (mode == 14) {
        assert(matches(caller, "000000"));
        assert(!word(item_scalars) && !word((char *)item_scalars + 8));
    }
    if (mode < 10) {
        assert(leaves == (unsigned)(mode == 5 || mode == 7));
        assert(matches(caller, "00000121300000"));
        assert(!word(scalar_output));
    }
    detached = 1;
    return __real_kr_detach_v1(ctx);
}
