#ifndef _XOPEN_SOURCE
#define _XOPEN_SOURCE 700
#endif
#ifndef _POSIX_C_SOURCE
#define _POSIX_C_SOURCE 200809L
#endif
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <limits.h>
#include <math.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

struct Context;
struct Frame {
    struct Frame *previous;
    uint64_t count;
};

extern int32_t kr_enter_v1(struct Context *, struct Frame *, uint64_t);
extern int32_t kr_leave_v1(struct Context *, struct Frame *);
extern int32_t kr_runtime_v1(uint64_t limit, int32_t (*entry)(struct Context *, void *));
extern int32_t kr_alloc_v1(struct Context *, struct Frame *, uint64_t, uint64_t, uint64_t);
extern int32_t kr_alloc_refs_v1(struct Context *, struct Frame *, uint64_t, uint64_t);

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

static void kr_report_prefix(uint64_t offset) {
    const unsigned char *record = kr_sources_v1;
    if (record) {
        for (;;) {
            uint64_t base;
            memcpy(&base, record, sizeof base);
            const char *path = (const char *)(record + sizeof base);
            if (base <= offset) {
                fprintf(stderr, "runtime error at %s:byte %" PRIu64 ": ", path, offset - base);
                return;
            }
            record += sizeof base + strlen(path) + 1;
        }
    }
    fprintf(stderr, "runtime error at byte %" PRIu64 ": ", offset);
}

int32_t kr_fail_v1(struct Context *ctx, int64_t kind, uint64_t offset) {
    (void)ctx;
    const char *message = kind == 1  ? "integer overflow" :
                          kind == 2  ? "zero divisor" :
                          kind == 4  ? "heap exhausted" :
                          kind == 5  ? "invalid allocation" :
                          kind == 6  ? "unexpected end of input" :
                          kind == 7  ? "read failed" :
                          kind == 8  ? "invalid UTF-8" :
                          kind == 9  ? "line exceeds maximum length" :
                          kind == 10 ? "empty input" :
                          kind == 11 ? "invalid integer character" :
                          kind == 12 ? "integer parse overflow" :
                          kind == 13 ? "invalid float character" :
                          kind == 14 ? "float overflow" :
                          kind == 15 ? "cannot convert NaN to int" :
                          kind == 16 ? "cannot convert infinity to int" :
                          kind == 17 ? "float out of int range" :
                          kind == 18 ? "index out of bounds" :
                          kind == 19 ? "invalid random range" :
                          kind == 20 ? "negative repeat count" : "output failed";
    kr_report_prefix(offset);
    fprintf(stderr, "%s\n", message);
    return 70;
}

int32_t kr_fail_msg_v1(struct Context *ctx, const unsigned char *msg,
                       uint64_t length, uint64_t offset) {
    (void)ctx;
    kr_report_prefix(offset);
    if (length) fwrite(msg, 1, (size_t)length, stderr);
    fputc('\n', stderr);
    fflush(stderr);
    return 70;
}

static size_t kr_format_i64(int64_t value, char out[24]) {
    uint64_t mag = value < 0 ? (uint64_t)0 - (uint64_t)value : (uint64_t)value;
    char tmp[24];
    size_t n = 0;
    do {
        tmp[n++] = (char)('0' + (mag % 10));
        mag /= 10;
    } while (mag != 0);
    size_t pos = 0;
    if (value < 0) out[pos++] = '-';
    while (n > 0) out[pos++] = tmp[--n];
    return pos;
}

int32_t kr_print_v1(struct Context *ctx, const unsigned char *bytes,
                    uint64_t length, uint64_t offset) {
    if ((length && fwrite(bytes, 1, length, stdout) != length) ||
        fputc('\n', stdout) == EOF || fflush(stdout) == EOF)
        return kr_fail_v1(ctx, 3, offset);
    return 0;
}

int32_t kr_print_int_v1(struct Context *ctx, int64_t value, uint64_t offset) {
    char buf[24];
    size_t len = kr_format_i64(value, buf);
    return kr_print_v1(ctx, (const unsigned char *)buf, len, offset);
}

int32_t kr_print_bool_v1(struct Context *ctx, uint64_t value, uint64_t offset) {
    const unsigned char *s = value ? (const unsigned char *)"true" : (const unsigned char *)"false";
    uint64_t len = value ? 4 : 5;
    return kr_print_v1(ctx, s, len, offset);
}

int32_t kr_write_bytes_v1(const unsigned char *bytes, uint64_t length) {
    uint64_t written = 0;
    int retries = 0;
    while (written < length) {
        errno = 0;
        size_t chunk = (size_t)(length - written);
        size_t n = fwrite(bytes + written, 1, chunk, stdout);
        written += (uint64_t)n;
        if (written == length) break;
        if (ferror(stdout)) {
            if (errno == EINTR && retries < 16) {
                clearerr(stdout);
                retries++;
                continue;
            }
            clearerr(stdout);
            return 1;
        }
        return 1;
    }
    return 0;
}

int32_t kr_write_int_v1(int64_t value) {
    char buf[24];
    size_t len = kr_format_i64(value, buf);
    return kr_write_bytes_v1((const unsigned char *)buf, (uint64_t)len);
}

int32_t kr_write_bool_v1(uint64_t value) {
    const unsigned char *s = value ? (const unsigned char *)"true" : (const unsigned char *)"false";
    uint64_t len = value ? 4 : 5;
    return kr_write_bytes_v1(s, len);
}

int32_t kr_flush_v1(void) {
    int retries = 0;
    for (;;) {
        errno = 0;
        if (fflush(stdout) == 0) return 0;
        if (errno == EINTR && retries < 16) {
            clearerr(stdout);
            retries++;
            continue;
        }
        clearerr(stdout);
        return 2;
    }
}

int32_t kr_int_str_len_v1(int64_t value) {
    char buf[24];
    return (int32_t)kr_format_i64(value, buf);
}

int32_t kr_int_to_str_v1(int64_t value, unsigned char *out) {
    char buf[24];
    size_t len = kr_format_i64(value, buf);
    memcpy(out, buf, len);
    return 0;
}

int32_t kr_parse_int_v1(const unsigned char *bytes, uint64_t length,
                        int64_t *out_value, int64_t *out_pos) {
    if (length == 0) {
        *out_pos = 0;
        return 1;
    }
    uint64_t i = 0;
    int neg = 0;
    if (bytes[0] == '-' || bytes[0] == '+') {
        neg = (bytes[0] == '-');
        i = 1;
        if (i == length) {
            *out_pos = 1;
            return 2;
        }
    }
    uint64_t limit = neg ? ((uint64_t)INT64_MAX + 1u) : (uint64_t)INT64_MAX;
    uint64_t acc = 0;
    for (; i < length; i++) {
        unsigned char c = bytes[i];
        if (c < '0' || c > '9') {
            *out_pos = (int64_t)i;
            return 2;
        }
        uint64_t digit = (uint64_t)(c - '0');
        if (acc > (limit - digit) / 10u) {
            *out_pos = (int64_t)i;
            return 3;
        }
        acc = acc * 10u + digit;
    }
    if (neg) {
        *out_value = (acc == ((uint64_t)INT64_MAX + 1u)) ? INT64_MIN : -(int64_t)acc;
    } else {
        *out_value = (int64_t)acc;
    }
    *out_pos = 0;
    return 0;
}

static int kr_valid_utf8(const unsigned char *s, size_t len) {
    size_t i = 0;
    while (i < len) {
        unsigned char c = s[i];
        if (c < 0x80) {
            i += 1;
        } else if (c >= 0xC2 && c <= 0xDF) {
            if (i + 1 >= len || (s[i + 1] & 0xC0) != 0x80) return 0;
            i += 2;
        } else if (c == 0xE0) {
            if (i + 2 >= len || s[i + 1] < 0xA0 || s[i + 1] > 0xBF || (s[i + 2] & 0xC0) != 0x80) return 0;
            i += 3;
        } else if ((c >= 0xE1 && c <= 0xEC) || (c >= 0xEE && c <= 0xEF)) {
            if (i + 2 >= len || (s[i + 1] & 0xC0) != 0x80 || (s[i + 2] & 0xC0) != 0x80) return 0;
            i += 3;
        } else if (c == 0xED) {
            if (i + 2 >= len || s[i + 1] < 0x80 || s[i + 1] > 0x9F || (s[i + 2] & 0xC0) != 0x80) return 0;
            i += 3;
        } else if (c == 0xF0) {
            if (i + 3 >= len || s[i + 1] < 0x90 || s[i + 1] > 0xBF ||
                (s[i + 2] & 0xC0) != 0x80 || (s[i + 3] & 0xC0) != 0x80) return 0;
            i += 4;
        } else if (c >= 0xF1 && c <= 0xF3) {
            if (i + 3 >= len || (s[i + 1] & 0xC0) != 0x80 ||
                (s[i + 2] & 0xC0) != 0x80 || (s[i + 3] & 0xC0) != 0x80) return 0;
            i += 4;
        } else if (c == 0xF4) {
            if (i + 3 >= len || s[i + 1] < 0x80 || s[i + 1] > 0x8F ||
                (s[i + 2] & 0xC0) != 0x80 || (s[i + 3] & 0xC0) != 0x80) return 0;
            i += 4;
        } else {
            return 0;
        }
    }
    return 1;
}

int32_t kr_read_line_v1(unsigned char **out_buf, uint64_t *out_len) {
    const size_t MAX_LINE = 1024 * 1024;
    *out_buf = NULL;
    *out_len = 0;

    unsigned char *buf = NULL;
    size_t cap = 0;
    size_t len = 0;
    int retries = 0;
    int got_any = 0;

    for (;;) {
        errno = 0;
        int ch = fgetc(stdin);
        if (ch == EOF) {
            if (ferror(stdin)) {
                if (errno == EINTR && retries < 16) {
                    clearerr(stdin);
                    retries++;
                    continue;
                }
                clearerr(stdin);
                free(buf);
                return 3;
            }
            if (!got_any) {
                free(buf);
                return 1; // clean EOF -> Ok(None)
            }
            break;
        }
        got_any = 1;
        if (ch == '\n') {
            if (len > 0 && buf[len - 1] == '\r') len--;
            break;
        }
        if (len >= MAX_LINE) {
            // Drain remainder of overlong line until LF or EOF.
            int drain_retries = 0;
            for (;;) {
                errno = 0;
                int d = fgetc(stdin);
                if (d == '\n') break;
                if (d == EOF) {
                    if (ferror(stdin) && errno == EINTR && drain_retries < 16) {
                        clearerr(stdin);
                        drain_retries++;
                        continue;
                    }
                    clearerr(stdin);
                    break;
                }
            }
            free(buf);
            return 5;
        }
        if (len == cap) {
            size_t next = cap ? (cap * 2) : 64;
            if (next > MAX_LINE) next = MAX_LINE;
            unsigned char *grown = (unsigned char *)realloc(buf, next);
            if (!grown) {
                free(buf);
                return 3;
            }
            buf = grown;
            cap = next;
        }
        buf[len++] = (unsigned char)ch;
    }

    if (len > 0 && !kr_valid_utf8(buf, len)) {
        free(buf);
        return 4;
    }

    *out_buf = buf;
    *out_len = (uint64_t)len;
    return 0;
}

int32_t kr_copy_free_v1(unsigned char *out, unsigned char *buf, uint64_t len) {
    if (len > 0 && buf != NULL) memcpy(out, buf, (size_t)len);
    free(buf);
    return 0;
}

static double kr_bits_to_f64(uint64_t bits) {
    double v;
    memcpy(&v, &bits, sizeof v);
    return v;
}

static uint64_t kr_f64_to_bits(double v) {
    uint64_t bits;
    memcpy(&bits, &v, sizeof bits);
    return bits;
}

static size_t kr_format_f64(double value, char out[64]) {
    if (isnan(value)) {
        memcpy(out, "NaN", 3);
        return 3;
    }
    if (isinf(value)) {
        if (signbit(value)) {
            memcpy(out, "-inf", 4);
            return 4;
        }
        memcpy(out, "inf", 3);
        return 3;
    }
    if (value == 0.0) {
        if (signbit(value)) {
            memcpy(out, "-0.0", 4);
            return 4;
        }
        memcpy(out, "0.0", 3);
        return 3;
    }
    int n = snprintf(out, 64, "%.15g", value);
    if (n < 0 || n >= 64) {
        memcpy(out, "0.0", 3);
        return 3;
    }
    for (int i = 0; i < n; i++) {
        if (out[i] == ',') out[i] = '.';
    }
    if (strtod(out, NULL) != value) {
        n = snprintf(out, 64, "%.17g", value);
        if (n < 0 || n >= 64) {
            memcpy(out, "0.0", 3);
            return 3;
        }
        for (int i = 0; i < n; i++) {
            if (out[i] == ',') out[i] = '.';
        }
    }
    return (size_t)n;
}

int32_t kr_print_float_v1(struct Context *ctx, uint64_t bits, uint64_t offset) {
    char buf[64];
    size_t len = kr_format_f64(kr_bits_to_f64(bits), buf);
    return kr_print_v1(ctx, (const unsigned char *)buf, (uint64_t)len, offset);
}

int32_t kr_write_float_v1(uint64_t bits) {
    char buf[64];
    size_t len = kr_format_f64(kr_bits_to_f64(bits), buf);
    return kr_write_bytes_v1((const unsigned char *)buf, (uint64_t)len);
}

int32_t kr_float_str_len_v1(uint64_t bits) {
    char buf[64];
    return (int32_t)kr_format_f64(kr_bits_to_f64(bits), buf);
}

int32_t kr_float_to_str_v1(uint64_t bits, unsigned char *out) {
    char buf[64];
    size_t len = kr_format_f64(kr_bits_to_f64(bits), buf);
    memcpy(out, buf, len);
    return 0;
}

int32_t kr_parse_float_v1(const unsigned char *bytes, uint64_t length,
                          uint64_t *out_bits, int64_t *out_pos) {
    if (length == 0) {
        *out_pos = 0;
        return 1;
    }
    if (length == 3 && memcmp(bytes, "NaN", 3) == 0) {
        *out_bits = kr_f64_to_bits(NAN);
        *out_pos = 0;
        return 0;
    }
    if (length == 3 && memcmp(bytes, "inf", 3) == 0) {
        *out_bits = kr_f64_to_bits(INFINITY);
        *out_pos = 0;
        return 0;
    }
    if (length == 4 && memcmp(bytes, "+inf", 4) == 0) {
        *out_bits = kr_f64_to_bits(INFINITY);
        *out_pos = 0;
        return 0;
    }
    if (length == 4 && memcmp(bytes, "-inf", 4) == 0) {
        *out_bits = kr_f64_to_bits(-INFINITY);
        *out_pos = 0;
        return 0;
    }
    uint64_t i = 0;
    if (bytes[i] == '+' || bytes[i] == '-') i++;
    uint64_t int_digits = 0;
    while (i < length && bytes[i] >= '0' && bytes[i] <= '9') {
        int_digits++;
        i++;
    }
    uint64_t frac_digits = 0;
    if (i < length && bytes[i] == '.') {
        i++;
        while (i < length && bytes[i] >= '0' && bytes[i] <= '9') {
            frac_digits++;
            i++;
        }
    }
    if (int_digits == 0 && frac_digits == 0) {
        *out_pos = (int64_t)(i < length ? i : length);
        return 2;
    }
    if (i < length && (bytes[i] == 'e' || bytes[i] == 'E')) {
        i++;
        if (i < length && (bytes[i] == '+' || bytes[i] == '-')) i++;
        uint64_t exp_digits = 0;
        while (i < length && bytes[i] >= '0' && bytes[i] <= '9') {
            exp_digits++;
            i++;
        }
        if (exp_digits == 0) {
            *out_pos = (int64_t)(i < length ? i : length);
            return 2;
        }
    }
    if (i != length) {
        *out_pos = (int64_t)i;
        return 2;
    }
    if (length > 1024) {
        *out_pos = 0;
        return 3;
    }
    char tmp[1025];
    memcpy(tmp, bytes, (size_t)length);
    tmp[length] = '\0';
    errno = 0;
    char *endptr = NULL;
    double val = strtod(tmp, &endptr);
    if (endptr != tmp + length) {
        *out_pos = (int64_t)(endptr ? (endptr - tmp) : 0);
        return 2;
    }
    if (errno == ERANGE && isinf(val)) {
        *out_pos = 0;
        return 3;
    }
    *out_bits = kr_f64_to_bits(val);
    *out_pos = 0;
    return 0;
}

int32_t kr_float_to_int_v1(uint64_t bits, int64_t *out_value) {
    double v = kr_bits_to_f64(bits);
    if (isnan(v)) return 1;
    if (isinf(v)) return 2;
    if (v < -9223372036854775808.0 || v >= 9223372036854775808.0) return 3;
    *out_value = (int64_t)v;
    return 0;
}

uint64_t kr_math_unary_v1(int64_t op, uint64_t bits) {
    double x = kr_bits_to_f64(bits);
    double r = 0.0;
    switch (op) {
        case 0: r = fabs(x); break;
        case 1: r = sqrt(x); break;
        case 2: r = floor(x); break;
        case 3: r = ceil(x); break;
        case 4: r = rint(x); break;
        case 5: r = sin(x); break;
        case 6: r = cos(x); break;
        case 7: r = tan(x); break;
        case 8: r = log(x); break;
        case 9: r = log10(x); break;
        case 10: r = exp(x); break;
        default: r = NAN; break;
    }
    return kr_f64_to_bits(r);
}

uint64_t kr_math_binary_v1(int64_t op, uint64_t a_bits, uint64_t b_bits) {
    double a = kr_bits_to_f64(a_bits);
    double b = kr_bits_to_f64(b_bits);
    double r = 0.0;
    switch (op) {
        case 0: r = pow(a, b); break;
        case 1: r = fmin(a, b); break;
        case 2: r = fmax(a, b); break;
        default: r = NAN; break;
    }
    return kr_f64_to_bits(r);
}

static inline void **kr_obj_ptrs(void *hdr) {
    return (void **)((unsigned char *)hdr + 16);
}

static inline uint64_t *kr_obj_words(void *hdr) {
    return (uint64_t *)((unsigned char *)hdr + 16);
}

int32_t kr_list_new_v1(struct Context *ctx, struct Frame *caller_frame,
                       uint64_t slot_index, uint64_t offset) {
    int32_t st = kr_alloc_refs_v1(ctx, caller_frame, slot_index, 3);
    if (st != 0) {
        return st == 70 ? kr_fail_v1(ctx, 4, offset) : kr_fatal_v1(ctx);
    }
    void **caller_slots = (void **)(caller_frame + 1);
    void *list_hdr = caller_slots[slot_index];

    struct {
        struct Frame hdr;
        void *slots[1];
    } local;
    if (kr_enter_v1(ctx, &local.hdr, 1) != 0) return kr_fatal_v1(ctx);
    st = kr_alloc_v1(ctx, &local.hdr, 0, 16, 8);
    if (st != 0) {
        if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
        return st == 70 ? kr_fail_v1(ctx, 4, offset) : kr_fatal_v1(ctx);
    }
    void *meta = local.slots[0];
    uint64_t *m = kr_obj_words(meta);
    m[0] = 0; // len
    m[1] = 0; // cap
    void **slots = kr_obj_ptrs(list_hdr);
    slots[0] = meta;
    slots[1] = NULL;
    slots[2] = NULL;
    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
    return 0;
}

int64_t kr_list_len_v1(void *list_hdr) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    return (int64_t)m[0];
}

static int32_t kr_list_grow(struct Context *ctx, void *list_hdr,
                            uint64_t sw, uint64_t mw, uint64_t offset) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    uint64_t len = m[0];
    uint64_t cap = m[1];
    uint64_t new_cap = cap == 0 ? 4 : cap * 2;
    if (new_cap < cap || new_cap > (UINT64_C(1) << 28)) {
        return kr_fail_v1(ctx, 4, offset);
    }
    if (sw > 0 && new_cap > (UINT64_MAX / 8) / sw) {
        return kr_fail_v1(ctx, 4, offset);
    }
    if (mw > 0 && new_cap > (UINT64_MAX / 8) / mw) {
        return kr_fail_v1(ctx, 4, offset);
    }

    struct {
        struct Frame hdr;
        void *slots[2];
    } local;
    if (kr_enter_v1(ctx, &local.hdr, 2) != 0) return kr_fatal_v1(ctx);

    void *new_scalars = NULL;
    void *new_refs = NULL;
    if (sw > 0) {
        int32_t st = kr_alloc_v1(ctx, &local.hdr, 0, new_cap * sw * 8, 8);
        if (st != 0) {
            if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
            return st == 70 ? kr_fail_v1(ctx, 4, offset) : kr_fatal_v1(ctx);
        }
        new_scalars = local.slots[0];
    }
    if (mw > 0) {
        int32_t st = kr_alloc_refs_v1(ctx, &local.hdr, 1, new_cap * mw);
        if (st != 0) {
            if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
            return st == 70 ? kr_fail_v1(ctx, 4, offset) : kr_fatal_v1(ctx);
        }
        new_refs = local.slots[1];
    }

    if (sw > 0 && len > 0 && slots[1] != NULL) {
        memcpy(kr_obj_words(new_scalars), kr_obj_words(slots[1]), (size_t)(len * sw * 8));
    }
    if (mw > 0 && len > 0 && slots[2] != NULL) {
        memcpy(kr_obj_ptrs(new_refs), kr_obj_ptrs(slots[2]), (size_t)(len * mw * 8));
    }
    slots[1] = new_scalars;
    slots[2] = new_refs;
    m[1] = new_cap;

    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
    return 0;
}

int32_t kr_list_push_v1(struct Context *ctx, void *list_hdr, uint64_t sw, uint64_t mw,
                        const void *scalar_src, const void *ref_src, uint64_t offset) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    if (m[0] == m[1]) {
        int32_t st = kr_list_grow(ctx, list_hdr, sw, mw, offset);
        if (st != 0) return st;
    }
    uint64_t idx = m[0];
    if (sw > 0) {
        memcpy(kr_obj_words(slots[1]) + idx * sw, scalar_src, (size_t)(sw * 8));
    }
    if (mw > 0) {
        memcpy(kr_obj_ptrs(slots[2]) + idx * mw, ref_src, (size_t)(mw * 8));
    }
    m[0] = idx + 1;
    return 0;
}

int32_t kr_list_get_v1(struct Context *ctx, void *list_hdr, int64_t index,
                       uint64_t sw, uint64_t mw, void *scalar_dst, void *ref_dst,
                       uint64_t offset) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    if (index < 0 || (uint64_t)index >= m[0]) {
        return kr_fail_v1(ctx, 18, offset);
    }
    uint64_t idx = (uint64_t)index;
    if (sw > 0) {
        memcpy(scalar_dst, kr_obj_words(slots[1]) + idx * sw, (size_t)(sw * 8));
    }
    if (mw > 0) {
        memcpy(ref_dst, kr_obj_ptrs(slots[2]) + idx * mw, (size_t)(mw * 8));
    }
    return 0;
}

int32_t kr_list_get_opt_v1(void *list_hdr, int64_t index, uint64_t sw, uint64_t mw,
                           void *scalar_dst, void *ref_dst) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    if (index < 0 || (uint64_t)index >= m[0]) {
        return 0;
    }
    uint64_t idx = (uint64_t)index;
    if (sw > 0) {
        memcpy(scalar_dst, kr_obj_words(slots[1]) + idx * sw, (size_t)(sw * 8));
    }
    if (mw > 0) {
        memcpy(ref_dst, kr_obj_ptrs(slots[2]) + idx * mw, (size_t)(mw * 8));
    }
    return 1;
}

int32_t kr_list_set_v1(struct Context *ctx, void *list_hdr, int64_t index,
                       uint64_t sw, uint64_t mw, const void *scalar_src,
                       const void *ref_src, uint64_t offset) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    if (index < 0 || (uint64_t)index >= m[0]) {
        return kr_fail_v1(ctx, 18, offset);
    }
    uint64_t idx = (uint64_t)index;
    if (sw > 0) {
        memcpy(kr_obj_words(slots[1]) + idx * sw, scalar_src, (size_t)(sw * 8));
    }
    if (mw > 0) {
        memcpy(kr_obj_ptrs(slots[2]) + idx * mw, ref_src, (size_t)(mw * 8));
    }
    return 0;
}

int32_t kr_list_pop_v1(void *list_hdr, uint64_t sw, uint64_t mw,
                       void *scalar_dst, void *ref_dst) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    if (m[0] == 0) return 0;
    uint64_t idx = m[0] - 1;
    if (sw > 0) {
        memcpy(scalar_dst, kr_obj_words(slots[1]) + idx * sw, (size_t)(sw * 8));
    }
    if (mw > 0) {
        memcpy(ref_dst, kr_obj_ptrs(slots[2]) + idx * mw, (size_t)(mw * 8));
        memset(kr_obj_ptrs(slots[2]) + idx * mw, 0, (size_t)(mw * 8));
    }
    m[0] = idx;
    return 1;
}

int32_t kr_list_insert_v1(struct Context *ctx, void *list_hdr, int64_t index,
                          uint64_t sw, uint64_t mw, const void *scalar_src,
                          const void *ref_src, uint64_t offset) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    if (index < 0 || (uint64_t)index > m[0]) {
        return kr_fail_v1(ctx, 18, offset);
    }
    if (m[0] == m[1]) {
        int32_t st = kr_list_grow(ctx, list_hdr, sw, mw, offset);
        if (st != 0) return st;
    }
    uint64_t idx = (uint64_t)index;
    uint64_t tail = m[0] - idx;
    if (sw > 0) {
        uint64_t *base = kr_obj_words(slots[1]);
        if (tail > 0) memmove(base + (idx + 1) * sw, base + idx * sw, (size_t)(tail * sw * 8));
        memcpy(base + idx * sw, scalar_src, (size_t)(sw * 8));
    }
    if (mw > 0) {
        void **base = kr_obj_ptrs(slots[2]);
        if (tail > 0) memmove(base + (idx + 1) * mw, base + idx * mw, (size_t)(tail * mw * 8));
        memcpy(base + idx * mw, ref_src, (size_t)(mw * 8));
    }
    m[0] += 1;
    return 0;
}

int32_t kr_list_remove_v1(struct Context *ctx, void *list_hdr, int64_t index,
                          uint64_t sw, uint64_t mw, void *scalar_dst, void *ref_dst,
                          uint64_t offset) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    if (index < 0 || (uint64_t)index >= m[0]) {
        return kr_fail_v1(ctx, 18, offset);
    }
    uint64_t idx = (uint64_t)index;
    uint64_t tail = m[0] - idx - 1;
    if (sw > 0) {
        uint64_t *base = kr_obj_words(slots[1]);
        memcpy(scalar_dst, base + idx * sw, (size_t)(sw * 8));
        if (tail > 0) memmove(base + idx * sw, base + (idx + 1) * sw, (size_t)(tail * sw * 8));
    }
    if (mw > 0) {
        void **base = kr_obj_ptrs(slots[2]);
        memcpy(ref_dst, base + idx * mw, (size_t)(mw * 8));
        if (tail > 0) memmove(base + idx * mw, base + (idx + 1) * mw, (size_t)(tail * mw * 8));
        memset(base + (m[0] - 1) * mw, 0, (size_t)(mw * 8));
    }
    m[0] -= 1;
    return 0;
}

int32_t kr_list_clear_v1(void *list_hdr, uint64_t mw) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    uint64_t len = m[0];
    if (mw > 0 && len > 0 && slots[2] != NULL) {
        memset(kr_obj_ptrs(slots[2]), 0, (size_t)(len * mw * 8));
    }
    m[0] = 0;
    return 0;
}

int32_t kr_equal_v1(const unsigned char *a, uint64_t n,
                    const unsigned char *b, uint64_t m);

int32_t kr_list_contains_v1(void *list_hdr, int64_t kind, uint64_t needle) {
    void **slots = kr_obj_ptrs(list_hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    uint64_t len = m[0];
    if (len == 0) return 0;
    if (kind == 0) {
        uint64_t *arr = kr_obj_words(slots[1]);
        for (uint64_t i = 0; i < len; i++) {
            if (arr[i] == needle) return 1;
        }
        return 0;
    }
    if (kind == 1) {
        double target = kr_bits_to_f64(needle);
        uint64_t *arr = kr_obj_words(slots[1]);
        for (uint64_t i = 0; i < len; i++) {
            if (kr_bits_to_f64(arr[i]) == target) return 1;
        }
        return 0;
    }
    // kind == 2: managed str pointer
    const unsigned char *n_hdr = (const unsigned char *)(uintptr_t)needle;
    uint64_t n_len;
    memcpy(&n_len, n_hdr + 8, sizeof n_len);
    const unsigned char *n_bytes = n_hdr + 16;
    void **arr = kr_obj_ptrs(slots[2]);
    for (uint64_t i = 0; i < len; i++) {
        const unsigned char *e_hdr = (const unsigned char *)arr[i];
        uint64_t e_len;
        memcpy(&e_len, e_hdr + 8, sizeof e_len);
        if (kr_equal_v1(e_hdr + 16, e_len, n_bytes, n_len)) return 1;
    }
    return 0;
}

static uint32_t kr_utf8_decode(const unsigned char *p, uint64_t n, uint64_t *step) {
    if (n == 0) {
        *step = 0;
        return 0;
    }
    unsigned char b0 = p[0];
    if (b0 < 0x80) {
        *step = 1;
        return (uint32_t)b0;
    }
    if ((b0 & 0xE0) == 0xC0 && n >= 2) {
        *step = 2;
        return ((uint32_t)(b0 & 0x1F) << 6) | (uint32_t)(p[1] & 0x3F);
    }
    if ((b0 & 0xF0) == 0xE0 && n >= 3) {
        *step = 3;
        return ((uint32_t)(b0 & 0x0F) << 12) | ((uint32_t)(p[1] & 0x3F) << 6) |
               (uint32_t)(p[2] & 0x3F);
    }
    if ((b0 & 0xF8) == 0xF0 && n >= 4) {
        *step = 4;
        return ((uint32_t)(b0 & 0x07) << 18) | ((uint32_t)(p[1] & 0x3F) << 12) |
               ((uint32_t)(p[2] & 0x3F) << 6) | (uint32_t)(p[3] & 0x3F);
    }
    *step = 1;
    return 0xFFFD;
}

static uint64_t kr_utf8_encode(uint32_t cp, unsigned char out[4]) {
    if (cp < 0x80) {
        out[0] = (unsigned char)cp;
        return 1;
    }
    if (cp < 0x800) {
        out[0] = (unsigned char)(0xC0 | (cp >> 6));
        out[1] = (unsigned char)(0x80 | (cp & 0x3F));
        return 2;
    }
    if (cp < 0x10000) {
        out[0] = (unsigned char)(0xE0 | (cp >> 12));
        out[1] = (unsigned char)(0x80 | ((cp >> 6) & 0x3F));
        out[2] = (unsigned char)(0x80 | (cp & 0x3F));
        return 3;
    }
    out[0] = (unsigned char)(0xF0 | (cp >> 18));
    out[1] = (unsigned char)(0x80 | ((cp >> 12) & 0x3F));
    out[2] = (unsigned char)(0x80 | ((cp >> 6) & 0x3F));
    out[3] = (unsigned char)(0x80 | (cp & 0x3F));
    return 4;
}

static int kr_is_unicode_space(uint32_t cp) {
    if (cp == 0x20 || (cp >= 0x09 && cp <= 0x0D)) return 1;
    if (cp == 0x85 || cp == 0xA0 || cp == 0x1680) return 1;
    if (cp >= 0x2000 && cp <= 0x200A) return 1;
    if (cp == 0x2028 || cp == 0x2029 || cp == 0x202F || cp == 0x205F || cp == 0x3000) return 1;
    return 0;
}

static uint32_t kr_unicode_to_upper(uint32_t cp) {
    if (cp >= 'a' && cp <= 'z') return cp - 32;
    if ((cp >= 0x00E0 && cp <= 0x00F6) || (cp >= 0x00F8 && cp <= 0x00FE)) return cp - 32;
    if (cp == 0x00FF) return 0x0178;
    if (cp == 0x0131) return 'I';
    if (cp >= 0x0101 && cp <= 0x012F && (cp & 1) == 1) return cp - 1;
    if (cp >= 0x0133 && cp <= 0x0137 && (cp & 1) == 1) return cp - 1;
    if (cp >= 0x013A && cp <= 0x0148 && (cp & 1) == 0) return cp - 1;
    if (cp >= 0x014B && cp <= 0x0177 && (cp & 1) == 1) return cp - 1;
    if (cp >= 0x017A && cp <= 0x017E && (cp & 1) == 0) return cp - 1;
    return cp;
}

static uint32_t kr_unicode_to_lower(uint32_t cp) {
    if (cp >= 'A' && cp <= 'Z') return cp + 32;
    if ((cp >= 0x00C0 && cp <= 0x00D6) || (cp >= 0x00D8 && cp <= 0x00DE)) return cp + 32;
    if (cp == 0x0178) return 0x00FF;
    if (cp == 0x0130) return 'i';
    if (cp >= 0x0100 && cp <= 0x012E && (cp & 1) == 0) return cp + 1;
    if (cp >= 0x0132 && cp <= 0x0136 && (cp & 1) == 0) return cp + 1;
    if (cp >= 0x0139 && cp <= 0x0147 && (cp & 1) == 1) return cp + 1;
    if (cp >= 0x014A && cp <= 0x0176 && (cp & 1) == 0) return cp + 1;
    if (cp >= 0x0179 && cp <= 0x017D && (cp & 1) == 1) return cp + 1;
    return cp;
}

int64_t kr_str_len_v1(const unsigned char *p, uint64_t n) {
    uint64_t count = 0;
    for (uint64_t i = 0; i < n; i++) {
        if ((p[i] & 0xC0) != 0x80) count++;
    }
    return (int64_t)count;
}

int32_t kr_str_contains_v1(const unsigned char *a, uint64_t al,
                           const unsigned char *b, uint64_t bl) {
    if (bl == 0) return 1;
    if (bl > al) return 0;
    uint64_t limit = al - bl;
    for (uint64_t i = 0; i <= limit; i++) {
        if (a[i] == b[0] && memcmp(a + i, b, bl) == 0) return 1;
    }
    return 0;
}

int32_t kr_str_starts_with_v1(const unsigned char *a, uint64_t al,
                              const unsigned char *b, uint64_t bl) {
    return bl <= al && (bl == 0 || memcmp(a, b, bl) == 0);
}

int32_t kr_str_ends_with_v1(const unsigned char *a, uint64_t al,
                            const unsigned char *b, uint64_t bl) {
    return bl <= al && (bl == 0 || memcmp(a + (al - bl), b, bl) == 0);
}

static void **kr_frame_slots(struct Frame *frame) {
    return (void **)((unsigned char *)frame + 16);
}

int32_t kr_str_trim_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                       const unsigned char *shdr, int64_t mode, uint64_t at) {
    if (!shdr) return kr_fatal_v1(ctx);
    uint64_t n = 0;
    memcpy(&n, shdr + 8, sizeof(uint64_t));
    const unsigned char *p = shdr + 16;
    uint64_t start = 0;
    if (mode == 0 || mode == 1) {
        while (start < n) {
            uint64_t step = 0;
            uint32_t cp = kr_utf8_decode(p + start, n - start, &step);
            if (!kr_is_unicode_space(cp)) break;
            start += step;
        }
    }
    uint64_t end = n;
    if (mode == 0 || mode == 2) {
        end = start;
        uint64_t pos = start;
        while (pos < n) {
            uint64_t step = 0;
            uint32_t cp = kr_utf8_decode(p + pos, n - pos, &step);
            pos += step;
            if (!kr_is_unicode_space(cp)) end = pos;
        }
    }
    uint64_t out_len = end - start;
    int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    unsigned char *out_hdr = (unsigned char *)kr_frame_slots(frame)[slot];
    if (out_len > 0) memcpy(out_hdr + 16, p + start, out_len);
    return 0;
}

int32_t kr_str_repeat_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                         const unsigned char *shdr, int64_t count, uint64_t at) {
    if (!shdr) return kr_fatal_v1(ctx);
    if (count < 0) return kr_fail_v1(ctx, 20, at);
    uint64_t n = 0;
    memcpy(&n, shdr + 8, sizeof(uint64_t));
    const unsigned char *p = shdr + 16;
    uint64_t c = (uint64_t)count;
    if (n > 0 && c > UINT64_MAX / n) return kr_fail_v1(ctx, 4, at);
    uint64_t total = n * c;
    int32_t st = kr_alloc_v1(ctx, frame, slot, total, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    unsigned char *out = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
    if (n > 0) {
        for (uint64_t i = 0; i < c; i++) {
            memcpy(out + i * n, p, (size_t)n);
        }
    }
    return 0;
}

int32_t kr_str_find_v1(const unsigned char *a, uint64_t al,
                       const unsigned char *b, uint64_t bl, int64_t *opt_out) {
    opt_out[0] = 0;
    opt_out[1] = 0;
    if (bl == 0) {
        opt_out[0] = 1;
        opt_out[1] = 0;
        return 0;
    }
    if (bl > al) return 0;
    uint64_t limit = al - bl;
    uint64_t scalar_idx = 0;
    for (uint64_t i = 0; i <= limit; i++) {
        if (a[i] == b[0] && memcmp(a + i, b, (size_t)bl) == 0) {
            opt_out[0] = 1;
            opt_out[1] = (int64_t)scalar_idx;
            return 0;
        }
        if ((a[i] & 0xC0) != 0x80) scalar_idx++;
    }
    return 0;
}

int32_t kr_str_substring_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                            const unsigned char *shdr, int64_t start, int64_t end, uint64_t at) {
    if (!shdr) return kr_fatal_v1(ctx);
    if (start < 0 || end < start) return kr_fail_v1(ctx, 18, at);
    uint64_t n = 0;
    memcpy(&n, shdr + 8, sizeof(uint64_t));
    const unsigned char *p = shdr + 16;
    uint64_t s_byte = 0, e_byte = 0;
    int found_s = (start == 0);
    int found_e = (end == 0);
    uint64_t scalar = 0;
    uint64_t pos = 0;
    while (pos < n && !(found_s && found_e)) {
        uint64_t step = 0;
        (void)kr_utf8_decode(p + pos, n - pos, &step);
        pos += step;
        scalar++;
        if (!found_s && (int64_t)scalar == start) {
            s_byte = pos;
            found_s = 1;
        }
        if (!found_e && (int64_t)scalar == end) {
            e_byte = pos;
            found_e = 1;
        }
    }
    if (!found_s || !found_e) return kr_fail_v1(ctx, 18, at);
    uint64_t out_len = e_byte - s_byte;
    int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    if (out_len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, p + s_byte, out_len);
    return 0;
}

int32_t kr_str_case_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                       const unsigned char *shdr, int64_t upper, uint64_t at) {
    if (!shdr) return kr_fatal_v1(ctx);
    uint64_t n = 0;
    memcpy(&n, shdr + 8, sizeof(uint64_t));
    const unsigned char *p = shdr + 16;
    uint64_t out_len = 0;
    uint64_t pos = 0;
    unsigned char tmp[4];
    while (pos < n) {
        uint64_t step = 0;
        uint32_t cp = kr_utf8_decode(p + pos, n - pos, &step);
        pos += step;
        uint32_t mapped = upper ? kr_unicode_to_upper(cp) : kr_unicode_to_lower(cp);
        uint64_t enc = kr_utf8_encode(mapped, tmp);
        if (out_len > UINT64_MAX - enc) {
            return kr_fail_v1(ctx, 4, at);
        }
        out_len += enc;
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    unsigned char *out_bytes = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
    uint64_t w = 0;
    pos = 0;
    while (pos < n) {
        uint64_t step = 0;
        uint32_t cp = kr_utf8_decode(p + pos, n - pos, &step);
        pos += step;
        uint32_t mapped = upper ? kr_unicode_to_upper(cp) : kr_unicode_to_lower(cp);
        uint64_t enc = kr_utf8_encode(mapped, tmp);
        memcpy(out_bytes + w, tmp, enc);
        w += enc;
    }
    return 0;
}

int32_t kr_str_replace_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                          const unsigned char *shdr, const unsigned char *fhdr,
                          const unsigned char *thdr, uint64_t at) {
    if (!shdr || !fhdr || !thdr) return kr_fatal_v1(ctx);
    uint64_t sl = 0, fl = 0, tl = 0;
    memcpy(&sl, shdr + 8, sizeof(uint64_t));
    memcpy(&fl, fhdr + 8, sizeof(uint64_t));
    memcpy(&tl, thdr + 8, sizeof(uint64_t));
    const unsigned char *sp = shdr + 16;
    const unsigned char *fp = fhdr + 16;
    const unsigned char *tp = thdr + 16;

    uint64_t out_len = 0;
    if (fl == 0) {
        uint64_t scalars = (uint64_t)kr_str_len_v1(sp, sl);
        uint64_t insertions = scalars + 1;
        if (tl > 0 && insertions > UINT64_MAX / tl) {
            return kr_fail_v1(ctx, 4, at);
        }
        uint64_t ins_bytes = insertions * tl;
        if (ins_bytes > UINT64_MAX - sl) {
            return kr_fail_v1(ctx, 4, at);
        }
        out_len = sl + ins_bytes;
    } else {
        uint64_t i = 0;
        while (i < sl) {
            if (i + fl <= sl && sp[i] == fp[0] && memcmp(sp + i, fp, fl) == 0) {
                if (out_len > UINT64_MAX - tl) {
                    return kr_fail_v1(ctx, 4, at);
                }
                out_len += tl;
                i += fl;
            } else {
                if (out_len == UINT64_MAX) {
                    return kr_fail_v1(ctx, 4, at);
                }
                out_len += 1;
                i += 1;
            }
        }
    }

    int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    unsigned char *out = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
    uint64_t w = 0;
    if (fl == 0) {
        if (tl > 0) {
            memcpy(out + w, tp, tl);
            w += tl;
        }
        uint64_t pos = 0;
        while (pos < sl) {
            uint64_t step = 0;
            (void)kr_utf8_decode(sp + pos, sl - pos, &step);
            memcpy(out + w, sp + pos, step);
            w += step;
            pos += step;
            if (tl > 0) {
                memcpy(out + w, tp, tl);
                w += tl;
            }
        }
    } else {
        uint64_t i = 0;
        while (i < sl) {
            if (i + fl <= sl && sp[i] == fp[0] && memcmp(sp + i, fp, fl) == 0) {
                if (tl > 0) {
                    memcpy(out + w, tp, tl);
                    w += tl;
                }
                i += fl;
            } else {
                out[w++] = sp[i++];
            }
        }
    }
    return 0;
}

int32_t kr_str_split_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                        const unsigned char *shdr, const unsigned char *dhdr, uint64_t at) {
    if (!shdr || !dhdr) return kr_fatal_v1(ctx);
    uint64_t sl = 0, dl = 0;
    memcpy(&sl, shdr + 8, sizeof(uint64_t));
    memcpy(&dl, dhdr + 8, sizeof(uint64_t));
    const unsigned char *sp = shdr + 16;
    const unsigned char *dp = dhdr + 16;

    struct {
        struct Frame hdr;
        void *slots[2];
    } local;
    local.slots[0] = NULL;
    local.slots[1] = NULL;
    if (kr_enter_v1(ctx, &local.hdr, 2) != 0) return kr_fatal_v1(ctx);

    int32_t st = kr_list_new_v1(ctx, &local.hdr, 0, at);
    if (st != 0) {
        if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
        return st;
    }

    if (dl == 0) {
        uint64_t pos = 0;
        while (pos < sl) {
            uint64_t step = 0;
            (void)kr_utf8_decode(sp + pos, sl - pos, &step);
            st = kr_alloc_v1(ctx, &local.hdr, 1, step, 1);
            if (st != 0) {
                if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
                return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
            }
            memcpy((unsigned char *)local.slots[1] + 16, sp + pos, step);
            st = kr_list_push_v1(ctx, local.slots[0], 0, 1, NULL, &local.slots[1], at);
            if (st != 0) {
                if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
                return st;
            }
            local.slots[1] = NULL;
            pos += step;
        }
    } else {
        uint64_t start = 0;
        uint64_t i = 0;
        while (i <= sl) {
            int matched = (i + dl <= sl && sp[i] == dp[0] && memcmp(sp + i, dp, dl) == 0);
            if (matched || i == sl) {
                uint64_t seg_len = i - start;
                st = kr_alloc_v1(ctx, &local.hdr, 1, seg_len, 1);
                if (st != 0) {
                    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
                    return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
                }
                if (seg_len > 0) memcpy((unsigned char *)local.slots[1] + 16, sp + start, seg_len);
                st = kr_list_push_v1(ctx, local.slots[0], 0, 1, NULL, &local.slots[1], at);
                if (st != 0) {
                    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
                    return st;
                }
                local.slots[1] = NULL;
                if (!matched) break;
                i += dl;
                start = i;
            } else {
                i++;
            }
        }
    }

    kr_frame_slots(frame)[slot] = local.slots[0];
    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
    return 0;
}

int32_t kr_list_join_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                        void *lhdr, const unsigned char *shdr, uint64_t at) {
    if (!lhdr || !shdr) return kr_fatal_v1(ctx);
    void **lslots = kr_obj_ptrs(lhdr);
    uint64_t len = kr_obj_words(lslots[0])[0];
    uint64_t sep_len = 0;
    memcpy(&sep_len, shdr + 8, sizeof(uint64_t));
    const unsigned char *sep = shdr + 16;

    uint64_t total = 0;
    void **refs = lslots[2] ? kr_obj_ptrs(lslots[2]) : NULL;
    for (uint64_t i = 0; i < len; i++) {
        const unsigned char *ehdr = (const unsigned char *)refs[i];
        uint64_t el = 0;
        memcpy(&el, ehdr + 8, sizeof(uint64_t));
        if (total > UINT64_MAX - el) {
            return kr_fail_v1(ctx, 4, at);
        }
        total += el;
        if (i + 1 < len) {
            if (total > UINT64_MAX - sep_len) {
                return kr_fail_v1(ctx, 4, at);
            }
            total += sep_len;
        }
    }

    int32_t st = kr_alloc_v1(ctx, frame, slot, total, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    unsigned char *out = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
    uint64_t w = 0;
    for (uint64_t i = 0; i < len; i++) {
        const unsigned char *ehdr = (const unsigned char *)refs[i];
        uint64_t el = 0;
        memcpy(&el, ehdr + 8, sizeof(uint64_t));
        if (el > 0) {
            memcpy(out + w, ehdr + 16, el);
            w += el;
        }
        if (i + 1 < len && sep_len > 0) {
            memcpy(out + w, sep, sep_len);
            w += sep_len;
        }
    }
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

static int kr_argc = 0;
static char **kr_argv = NULL;

__attribute__((constructor))
static void kr_capture_argv(int argc, char **argv) {
    kr_argc = argc;
    kr_argv = argv;
}

int32_t kr_env_args_v1(struct Context *ctx, struct Frame *frame, uint64_t slot, uint64_t at) {
    struct {
        struct Frame hdr;
        void *slots[2];
    } local;
    local.slots[0] = NULL;
    local.slots[1] = NULL;
    if (kr_enter_v1(ctx, &local.hdr, 2) != 0) return kr_fatal_v1(ctx);

    int32_t st = kr_list_new_v1(ctx, &local.hdr, 0, at);
    if (st != 0) {
        if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
        return st;
    }

    for (int i = 0; i < kr_argc; i++) {
        const unsigned char *arg = (const unsigned char *)kr_argv[i];
        uint64_t len = arg ? (uint64_t)strlen((const char *)arg) : 0;
        if (!kr_valid_utf8(arg, len)) {
            if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
            return kr_fail_v1(ctx, 8, at);
        }
        st = kr_alloc_v1(ctx, &local.hdr, 1, len, 1);
        if (st != 0) {
            if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        if (len > 0) memcpy((unsigned char *)local.slots[1] + 16, arg, len);
        st = kr_list_push_v1(ctx, local.slots[0], 0, 1, NULL, &local.slots[1], at);
        if (st != 0) {
            if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
            return st;
        }
        local.slots[1] = NULL;
    }

    kr_frame_slots(frame)[slot] = local.slots[0];
    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
    return 0;
}

int32_t kr_env_get_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                      int64_t *tag_out, const unsigned char *name_hdr, uint64_t at) {
    if (!name_hdr || !tag_out) return kr_fatal_v1(ctx);
    *tag_out = 0;
    uint64_t nlen = 0;
    memcpy(&nlen, name_hdr + 8, sizeof(uint64_t));
    const unsigned char *np = name_hdr + 16;
    if (nlen == 0 || nlen > 65536 || memchr(np, 0, nlen) != NULL) return 0;
    char *cname = (char *)malloc(nlen + 1);
    if (!cname) return kr_fail_v1(ctx, 4, at);
    memcpy(cname, np, nlen);
    cname[nlen] = '\0';
    const char *val = getenv(cname);
    free(cname);
    if (!val) return 0;
    uint64_t vlen = (uint64_t)strlen(val);
    if (!kr_valid_utf8((const unsigned char *)val, vlen)) {
        return kr_fail_v1(ctx, 8, at);
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, vlen, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    if (vlen > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, val, vlen);
    *tag_out = 1;
    return 0;
}

int32_t kr_env_exit_v1(int64_t code) {
    fflush(stdout);
    fflush(stderr);
    exit((int)(code & 0xFF));
    return 0;
}

int32_t kr_path_join_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                        const unsigned char *ahdr, const unsigned char *bhdr, uint64_t at) {
    if (!ahdr || !bhdr) return kr_fatal_v1(ctx);
    uint64_t al = 0, bl = 0;
    memcpy(&al, ahdr + 8, sizeof(uint64_t));
    memcpy(&bl, bhdr + 8, sizeof(uint64_t));
    const unsigned char *ap = ahdr + 16;
    const unsigned char *bp = bhdr + 16;

    if (al == 0 || (bl > 0 && bp[0] == '/')) {
        int32_t st = kr_alloc_v1(ctx, frame, slot, bl, 1);
        if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        if (bl > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, bp, bl);
        return 0;
    }
    if (bl == 0) {
        int32_t st = kr_alloc_v1(ctx, frame, slot, al, 1);
        if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, ap, al);
        return 0;
    }
    int need_slash = (ap[al - 1] != '/');
    uint64_t extra = need_slash ? 1 : 0;
    if (al > UINT64_MAX - extra || al + extra > UINT64_MAX - bl) {
        return kr_fail_v1(ctx, 4, at);
    }
    uint64_t total = al + extra + bl;
    int32_t st = kr_alloc_v1(ctx, frame, slot, total, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    unsigned char *out = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
    memcpy(out, ap, al);
    if (need_slash) out[al] = '/';
    memcpy(out + al + extra, bp, bl);
    return 0;
}

int32_t kr_path_part_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                        int64_t *tag_out, const unsigned char *phdr, int64_t kind, uint64_t at) {
    if (!phdr || !tag_out) return kr_fatal_v1(ctx);
    *tag_out = 0;
    uint64_t n = 0;
    memcpy(&n, phdr + 8, sizeof(uint64_t));
    const unsigned char *p = phdr + 16;
    while (n > 1 && p[n - 1] == '/') n--;
    if (n == 0) return 0;

    uint64_t start = 0, len = 0;
    if (kind == 0) {
        // file_name
        if (n == 1 && p[0] == '/') return 0;
        uint64_t i = n;
        while (i > 0 && p[i - 1] != '/') i--;
        start = i;
        len = n - i;
    } else if (kind == 1) {
        // parent
        if (n == 1 && p[0] == '/') return 0;
        uint64_t i = n;
        while (i > 0 && p[i - 1] != '/') i--;
        if (i == 0) return 0;
        while (i > 1 && p[i - 1] == '/') i--;
        start = 0;
        len = i;
    } else {
        // extension or file stem
        if (n == 1 && p[0] == '/') return 0;
        uint64_t base = n;
        while (base > 0 && p[base - 1] != '/') base--;
        uint64_t dot = n;
        while (dot > base && p[dot - 1] != '.') dot--;
        if (kind == 3) {
            if ((n - base == 1 && p[base] == '.') ||
                (n - base == 2 && p[base] == '.' && p[base + 1] == '.')) return 0;
            start = base;
            len = (dot > base + 1 ? dot - 1 : n) - base;
        } else {
            if (dot <= base + 1 || dot == n) return 0;
            start = dot;
            len = n - dot;
        }
    }

    int32_t st = kr_alloc_v1(ctx, frame, slot, len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    if (len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, p + start, len);
    *tag_out = 1;
    return 0;
}

static int32_t kr_set_io_err(struct Context *ctx, struct Frame *frame, uint64_t slot,
                             int64_t *scalar_out, int64_t code, const char *msg, uint64_t at) {
    uint64_t len = (uint64_t)strlen(msg);
    int32_t st = kr_alloc_v1(ctx, frame, slot, len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, msg, len);
    scalar_out[0] = 1;
    scalar_out[1] = code;
    return 0;
}

static char *kr_cstr_path(const unsigned char *phdr) {
    uint64_t n = 0;
    memcpy(&n, phdr + 8, sizeof(uint64_t));
    const unsigned char *p = phdr + 16;
    if (n == 0 || n > 65536 || memchr(p, 0, n) != NULL) return NULL;
    char *out = (char *)malloc(n + 1);
    if (!out) return NULL;
    memcpy(out, p, n);
    out[n] = '\0';
    return out;
}

int32_t kr_fs_stat_v1(const unsigned char *phdr, int64_t kind) {
    if (!phdr) return 0;
    char *cpath = kr_cstr_path(phdr);
    if (!cpath) return 0;
    struct stat st;
    int rc = stat(cpath, &st);
    free(cpath);
    if (rc != 0) return 0;
    if (kind == 0) return 1;
    if (kind == 1) return S_ISREG(st.st_mode) ? 1 : 0;
    return S_ISDIR(st.st_mode) ? 1 : 0;
}

int32_t kr_fs_read_text_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                           int64_t *scalar_out, const unsigned char *phdr, uint64_t at) {
    if (!phdr || !scalar_out) return kr_fatal_v1(ctx);
    char *cpath = kr_cstr_path(phdr);
    if (!cpath) return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid path", at);
    FILE *fp = fopen(cpath, "rb");
    free(cpath);
    if (!fp) return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "open failed", at);

    const uint64_t max_bytes = UINT64_C(16) * 1024 * 1024;
    size_t cap = 4096;
    size_t len = 0;
    unsigned char *buf = (unsigned char *)malloc(cap);
    if (!buf) {
        fclose(fp);
        return kr_fail_v1(ctx, 4, at);
    }
    for (;;) {
        if (len == cap) {
            if (cap >= (size_t)max_bytes) {
                free(buf);
                fclose(fp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 5, "file exceeds maximum size", at);
            }
            size_t next = cap * 2;
            if (next > (size_t)max_bytes) next = (size_t)max_bytes;
            unsigned char *nbuf = (unsigned char *)realloc(buf, next);
            if (!nbuf) {
                free(buf);
                fclose(fp);
                return kr_fail_v1(ctx, 4, at);
            }
            buf = nbuf;
            cap = next;
        }
        size_t want = cap - len;
        size_t got = fread(buf + len, 1, want, fp);
        len += got;
        if (got < want) {
            if (ferror(fp)) {
                free(buf);
                fclose(fp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "read failed", at);
            }
            break;
        }
    }
    fclose(fp);
    if (!kr_valid_utf8(buf, (uint64_t)len)) {
        free(buf);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid UTF-8", at);
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, (uint64_t)len, 1);
    if (st != 0) {
        free(buf);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    if (len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, buf, len);
    free(buf);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_fs_write_text_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                            int64_t *scalar_out, const unsigned char *phdr,
                            const unsigned char *chdr, int64_t append, uint64_t at) {
    if (!phdr || !chdr || !scalar_out) return kr_fatal_v1(ctx);
    char *cpath = kr_cstr_path(phdr);
    if (!cpath) return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid path", at);
    FILE *fp = fopen(cpath, append ? "ab" : "wb");
    free(cpath);
    if (!fp) return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "open for write failed", at);

    uint64_t n = 0;
    memcpy(&n, chdr + 8, sizeof(uint64_t));
    const unsigned char *p = chdr + 16;
    uint64_t written = 0;
    int retries = 0;
    while (written < n) {
        size_t w = fwrite(p + written, 1, (size_t)(n - written), fp);
        if (w > 0) {
            written += (uint64_t)w;
            retries = 0;
        } else if (errno == EINTR && retries < 16) {
            clearerr(fp);
            retries++;
        } else {
            fclose(fp);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "write failed", at);
        }
    }
    if (fflush(fp) != 0) {
        fclose(fp);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 2, "flush failed", at);
    }
    if (fclose(fp) != 0) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "close failed", at);
    }
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

static int kr_cmp_str_hdr(const void *a, const void *b) {
    const unsigned char *sa = *(const unsigned char *const *)a;
    const unsigned char *sb = *(const unsigned char *const *)b;
    uint64_t la = 0, lb = 0;
    memcpy(&la, sa + 8, sizeof(uint64_t));
    memcpy(&lb, sb + 8, sizeof(uint64_t));
    uint64_t m = la < lb ? la : lb;
    int c = m > 0 ? memcmp(sa + 16, sb + 16, (size_t)m) : 0;
    if (c != 0) return c;
    return la < lb ? -1 : (la > lb ? 1 : 0);
}

int32_t kr_fs_list_dir_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                          int64_t *scalar_out, const unsigned char *phdr, uint64_t at) {
    if (!phdr || !scalar_out) return kr_fatal_v1(ctx);
    char *cpath = kr_cstr_path(phdr);
    if (!cpath) return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid path", at);
    DIR *dir = opendir(cpath);
    free(cpath);
    if (!dir) return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "open dir failed", at);

    struct {
        struct Frame hdr;
        void *slots[2];
    } local;
    local.slots[0] = NULL;
    local.slots[1] = NULL;
    if (kr_enter_v1(ctx, &local.hdr, 2) != 0) {
        closedir(dir);
        return kr_fatal_v1(ctx);
    }
    int32_t st = kr_list_new_v1(ctx, &local.hdr, 0, at);
    if (st != 0) {
        closedir(dir);
        if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
        return st;
    }

    for (;;) {
        errno = 0;
        struct dirent *ent = readdir(dir);
        if (!ent) {
            if (errno != 0) {
                closedir(dir);
                if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "read dir failed", at);
            }
            break;
        }
        const char *name = ent->d_name;
        if (strcmp(name, ".") == 0 || strcmp(name, "..") == 0) continue;
        uint64_t nlen = (uint64_t)strlen(name);
        if (!kr_valid_utf8((const unsigned char *)name, nlen)) {
            closedir(dir);
            if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid UTF-8", at);
        }
        st = kr_alloc_v1(ctx, &local.hdr, 1, nlen, 1);
        if (st != 0) {
            closedir(dir);
            if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        memcpy((unsigned char *)local.slots[1] + 16, name, (size_t)nlen);
        st = kr_list_push_v1(ctx, local.slots[0], 0, 1, NULL, &local.slots[1], at);
        if (st != 0) {
            closedir(dir);
            if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
            return st;
        }
        local.slots[1] = NULL;
    }
    closedir(dir);

    void **lslots = kr_obj_ptrs(local.slots[0]);
    uint64_t count = kr_obj_words(lslots[0])[0];
    if (count > 1 && lslots[2] != NULL) {
        qsort(kr_obj_ptrs(lslots[2]), (size_t)count, sizeof(void *), kr_cmp_str_hdr);
    }

    kr_frame_slots(frame)[slot] = local.slots[0];
    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

static int kr_create_dir_all(char *path) {
    for (char *end = path; ; end++) {
        if (*end != '/' && *end != '\0') continue;
        if (*end == '/' && (end == path || end[-1] == '/')) continue;
        char sep = *end;
        *end = '\0';
        if (mkdir(path, 0755) != 0) {
            struct stat st;
            if (errno != EEXIST || stat(path, &st) != 0 || !S_ISDIR(st.st_mode)) return -1;
        }
        if (!sep) return 0;
        *end = sep;
    }
}

int32_t kr_fs_dir_op_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                        int64_t *scalar_out, const unsigned char *phdr, int64_t kind, uint64_t at) {
    if (!phdr || !scalar_out) return kr_fatal_v1(ctx);
    char *cpath = kr_cstr_path(phdr);
    if (!cpath) return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid path", at);
    int rc;
    const char *error;
    switch (kind) {
        case 0: rc = mkdir(cpath, 0755); error = "create dir failed"; break;
        case 1: rc = unlink(cpath); error = "remove file failed"; break;
        case 2: rc = kr_create_dir_all(cpath); error = "create dir tree failed"; break;
        case 3: rc = rmdir(cpath); error = "remove dir failed"; break;
        default: free(cpath); return kr_fatal_v1(ctx);
    }
    free(cpath);
    if (rc != 0) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 1, error, at);
    }
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_time_sleep_ms_v1(int64_t ms) {
    if (ms <= 0) return 0;
    struct timespec req, rem;
    req.tv_sec = (time_t)(ms / 1000);
    req.tv_nsec = (long)((ms % 1000) * 1000000L);
    while (nanosleep(&req, &rem) == -1 && errno == EINTR) {
        req = rem;
    }
    return 0;
}

int64_t kr_time_now_v1(int64_t mode) {
    struct timespec ts;
    clockid_t clk = (mode == 2 || mode == 3) ? CLOCK_MONOTONIC : CLOCK_REALTIME;
    if (clock_gettime(clk, &ts) != 0) return 0;
    if (mode == 0) return (int64_t)ts.tv_sec;
    if (mode == 1 || mode == 2) return (int64_t)ts.tv_sec * 1000 + (int64_t)(ts.tv_nsec / 1000000L);
    return (int64_t)ts.tv_sec * 1000000000LL + (int64_t)ts.tv_nsec;
}

int32_t kr_time_format_utc_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                              int64_t unix_secs, uint64_t at) {
    time_t t = (time_t)unix_secs;
    struct tm tm_val;
    if (!gmtime_r(&t, &tm_val)) return kr_fail_v1(ctx, 1, at);
    char buf[32];
    int n = snprintf(buf, sizeof buf, "%04d-%02d-%02dT%02d:%02d:%02dZ",
                     tm_val.tm_year + 1900, tm_val.tm_mon + 1, tm_val.tm_mday,
                     tm_val.tm_hour, tm_val.tm_min, tm_val.tm_sec);
    if (n < 0 || (size_t)n >= sizeof buf) return kr_fatal_v1(ctx);
    int32_t st = kr_alloc_v1(ctx, frame, slot, (uint64_t)n, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, buf, (size_t)n);
    return 0;
}

static uint64_t kr_rand_u64(void) {
    uint64_t v = 0;
    int fd = open("/dev/urandom", O_RDONLY);
    if (fd >= 0) {
        ssize_t got = read(fd, &v, sizeof v);
        close(fd);
        if (got == (ssize_t)sizeof v) return v;
    }
    static uint64_t state = 0;
    if (state == 0) {
        struct timespec ts;
        clock_gettime(CLOCK_REALTIME, &ts);
        state = ((uint64_t)ts.tv_nsec ^ ((uint64_t)ts.tv_sec << 32) ^ (uint64_t)getpid()) | 1u;
    }
    state ^= state >> 12;
    state ^= state << 25;
    state ^= state >> 27;
    return state * UINT64_C(2685821657736338717);
}

static uint64_t kr_seeded_state = UINT64_C(0x9e3779b97f4a7c15);

int32_t kr_rand_seed_v1(int64_t s) {
    uint64_t u = (uint64_t)s;
    kr_seeded_state = u == 0 ? UINT64_C(0x9e3779b97f4a7c15) : u;
    return 0;
}

static uint64_t kr_seeded_u64(void) {
    uint64_t x = kr_seeded_state;
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    kr_seeded_state = x;
    return x * UINT64_C(2685821657736338717);
}

int64_t kr_rand_next_int_v1(void) {
    return (int64_t)kr_rand_u64();
}

int32_t kr_rand_int_range_v1(struct Context *ctx, int64_t lo, int64_t hi,
                             int64_t *out, int64_t seeded, uint64_t at) {
    if (!out) return kr_fatal_v1(ctx);
    if (lo >= hi) return kr_fail_v1(ctx, 19, at);
    uint64_t span = (uint64_t)hi - (uint64_t)lo;
    uint64_t limit = UINT64_MAX - (UINT64_MAX % span);
    uint64_t r = seeded ? kr_seeded_u64() : kr_rand_u64();
    while (r >= limit) r = seeded ? kr_seeded_u64() : kr_rand_u64();
    *out = (int64_t)((uint64_t)lo + (r % span));
    return 0;
}

int64_t kr_rand_float01_v1(void) {
    uint64_t r = kr_rand_u64() >> 11;
    double d = (double)r * (1.0 / 9007199254740992.0);
    int64_t bits = 0;
    memcpy(&bits, &d, sizeof bits);
    return bits;
}

// Safe argv-based process execution: uses fork() + execvp() directly with NO shell invocation.
int32_t kr_process_exec_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                           int64_t *scalar_out, const unsigned char *prog_hdr,
                           void *args_list, int64_t capture, uint64_t at) {
    if (!prog_hdr || !args_list || !scalar_out) return kr_fatal_v1(ctx);
    char *prog = kr_cstr_path(prog_hdr);
    if (!prog) return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid program name", at);

    void **lslots = kr_obj_ptrs(args_list);
    uint64_t argc = kr_obj_words(lslots[0])[0];
    if (argc > 4096) {
        free(prog);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 5, "too many process arguments", at);
    }
    char **argv = (char **)calloc((size_t)(argc + 2), sizeof(char *));
    if (!argv) {
        free(prog);
        return kr_fail_v1(ctx, 4, at);
    }
    argv[0] = prog;
    void **refs = lslots[2] ? kr_obj_ptrs(lslots[2]) : NULL;
    for (uint64_t i = 0; i < argc; i++) {
        const unsigned char *ahdr = (const unsigned char *)refs[i];
        uint64_t alen = 0;
        memcpy(&alen, ahdr + 8, sizeof(uint64_t));
        const unsigned char *ap = ahdr + 16;
        if (alen > 65536 || memchr(ap, 0, alen) != NULL) {
            for (uint64_t j = 0; j <= i; j++) free(argv[j]);
            free(argv);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid process argument", at);
        }
        char *copy = (char *)malloc((size_t)alen + 1);
        if (!copy) {
            for (uint64_t j = 0; j <= i; j++) free(argv[j]);
            free(argv);
            return kr_fail_v1(ctx, 4, at);
        }
        if (alen > 0) memcpy(copy, ap, (size_t)alen);
        copy[alen] = '\0';
        argv[i + 1] = copy;
    }
    argv[argc + 1] = NULL;

    int pipefd[2] = {-1, -1};
    if (capture && pipe(pipefd) != 0) {
        for (uint64_t j = 0; j <= argc; j++) free(argv[j]);
        free(argv);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "pipe failed", at);
    }

    fflush(stdout);
    fflush(stderr);
    pid_t pid = fork();
    if (pid < 0) {
        if (capture) {
            close(pipefd[0]);
            close(pipefd[1]);
        }
        for (uint64_t j = 0; j <= argc; j++) free(argv[j]);
        free(argv);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "fork failed", at);
    }
    if (pid == 0) {
        if (capture) {
            close(pipefd[0]);
            if (dup2(pipefd[1], STDOUT_FILENO) < 0) _exit(126);
            close(pipefd[1]);
        }
        execvp(argv[0], argv);
        _exit(127);
    }

    for (uint64_t j = 0; j <= argc; j++) free(argv[j]);
    free(argv);

    unsigned char *out_buf = NULL;
    size_t out_len = 0;
    int read_err = 0;
    int too_long = 0;
    if (capture) {
        close(pipefd[1]);
        const size_t max_bytes = 4 * 1024 * 1024;
        size_t cap = 4096;
        out_buf = (unsigned char *)malloc(cap);
        if (!out_buf) {
            read_err = 1;
        } else {
            for (;;) {
                if (out_len == cap) {
                    if (cap >= max_bytes) {
                        too_long = 1;
                        unsigned char drain[1024];
                        while (read(pipefd[0], drain, sizeof drain) > 0) {}
                        break;
                    }
                    size_t next = cap * 2;
                    if (next > max_bytes) next = max_bytes;
                    unsigned char *nbuf = (unsigned char *)realloc(out_buf, next);
                    if (!nbuf) {
                        read_err = 1;
                        break;
                    }
                    out_buf = nbuf;
                    cap = next;
                }
                ssize_t got = read(pipefd[0], out_buf + out_len, cap - out_len);
                if (got > 0) {
                    out_len += (size_t)got;
                } else if (got == 0) {
                    break;
                } else if (errno != EINTR) {
                    read_err = 1;
                    break;
                }
            }
        }
        close(pipefd[0]);
    }

    int wstatus = 0;
    while (waitpid(pid, &wstatus, 0) < 0) {
        if (errno != EINTR) {
            free(out_buf);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "waitpid failed", at);
        }
    }
    int64_t code = WIFEXITED(wstatus) ? (int64_t)WEXITSTATUS(wstatus)
                   : WIFSIGNALED(wstatus) ? (int64_t)(128 + WTERMSIG(wstatus))
                                          : -1;

    if (capture) {
        if (too_long) {
            free(out_buf);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 5, "process output too large", at);
        }
        if (read_err) {
            free(out_buf);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "process read failed", at);
        }
        if (!kr_valid_utf8(out_buf, (uint64_t)out_len)) {
            free(out_buf);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid UTF-8", at);
        }
        int32_t st = kr_alloc_v1(ctx, frame, slot, (uint64_t)out_len, 1);
        if (st != 0) {
            free(out_buf);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        if (out_len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, out_buf, out_len);
        free(out_buf);
    }

    scalar_out[0] = 0;
    scalar_out[1] = code;
    return 0;
}

int32_t kr_env_set_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                      int64_t *scalar_out, const unsigned char *nhdr,
                      const unsigned char *vhdr, uint64_t at) {
    if (!nhdr || !vhdr || !scalar_out) return kr_fatal_v1(ctx);
    uint64_t nlen = 0, vlen = 0;
    memcpy(&nlen, nhdr + 8, sizeof(uint64_t));
    memcpy(&vlen, vhdr + 8, sizeof(uint64_t));
    const unsigned char *np = nhdr + 16;
    const unsigned char *vp = vhdr + 16;
    if (nlen == 0 || nlen > 65536 || memchr(np, 0, nlen) != NULL || memchr(np, '=', nlen) != NULL) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid environment variable name", at);
    }
    if (vlen > 65536 || memchr(vp, 0, vlen) != NULL) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid environment variable value", at);
    }
    char *cn = (char *)malloc(nlen + 1);
    char *cv = (char *)malloc(vlen + 1);
    if (!cn || !cv) {
        free(cn);
        free(cv);
        return kr_fail_v1(ctx, 4, at);
    }
    memcpy(cn, np, nlen);
    cn[nlen] = '\0';
    if (vlen > 0) memcpy(cv, vp, vlen);
    cv[vlen] = '\0';
    int rc = setenv(cn, cv, 1);
    free(cn);
    free(cv);
    if (rc != 0) return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "setenv failed", at);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_env_remove_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                         int64_t *scalar_out, const unsigned char *nhdr, uint64_t at) {
    if (!nhdr || !scalar_out) return kr_fatal_v1(ctx);
    uint64_t nlen = 0;
    memcpy(&nlen, nhdr + 8, sizeof(uint64_t));
    const unsigned char *np = nhdr + 16;
    if (nlen == 0 || nlen > 65536 || memchr(np, 0, nlen) != NULL || memchr(np, '=', nlen) != NULL) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid environment variable name", at);
    }
    char *cn = (char *)malloc(nlen + 1);
    if (!cn) return kr_fail_v1(ctx, 4, at);
    memcpy(cn, np, nlen);
    cn[nlen] = '\0';
    int rc = unsetenv(cn);
    free(cn);
    if (rc != 0) return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "unsetenv failed", at);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_env_current_dir_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                              int64_t *scalar_out, uint64_t at) {
    if (!scalar_out) return kr_fatal_v1(ctx);
    char buf[PATH_MAX];
    if (!getcwd(buf, sizeof buf)) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "getcwd failed", at);
    }
    uint64_t len = (uint64_t)strlen(buf);
    if (!kr_valid_utf8((const unsigned char *)buf, len)) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid UTF-8", at);
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    if (len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, buf, len);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_env_home_dir_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                           int64_t *tag_out, uint64_t at) {
    if (!tag_out) return kr_fatal_v1(ctx);
    *tag_out = 0;
    const char *home = getenv("HOME");
    if (!home) return 0;
    uint64_t len = (uint64_t)strlen(home);
    if (!kr_valid_utf8((const unsigned char *)home, len)) return kr_fail_v1(ctx, 8, at);
    int32_t st = kr_alloc_v1(ctx, frame, slot, len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    if (len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, home, len);
    *tag_out = 1;
    return 0;
}

int32_t kr_path_is_abs_v1(const unsigned char *phdr) {
    if (!phdr) return 0;
    uint64_t n = 0;
    memcpy(&n, phdr + 8, sizeof(uint64_t));
    return (n > 0 && phdr[16] == '/') ? 1 : 0;
}

int32_t kr_path_normalize_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                             const unsigned char *phdr, uint64_t at) {
    if (!phdr) return kr_fatal_v1(ctx);
    uint64_t n = 0;
    memcpy(&n, phdr + 8, sizeof(uint64_t));
    const unsigned char *p = phdr + 16;
    int abs = (n > 0 && p[0] == '/');
    uint64_t *starts = (uint64_t *)malloc((size_t)(n + 1) * sizeof(uint64_t));
    uint64_t *lens = (uint64_t *)malloc((size_t)(n + 1) * sizeof(uint64_t));
    if (!starts || !lens) {
        free(starts);
        free(lens);
        return kr_fail_v1(ctx, 4, at);
    }
    uint64_t depth = 0;
    uint64_t i = 0;
    while (i < n) {
        while (i < n && p[i] == '/') i++;
        if (i >= n) break;
        uint64_t s = i;
        while (i < n && p[i] != '/') i++;
        uint64_t len = i - s;
        if (len == 1 && p[s] == '.') continue;
        if (len == 2 && p[s] == '.' && p[s + 1] == '.') {
            if (depth > 0 && !(lens[depth - 1] == 2 && p[starts[depth - 1]] == '.' && p[starts[depth - 1] + 1] == '.')) {
                depth--;
            } else if (!abs) {
                starts[depth] = s;
                lens[depth] = 2;
                depth++;
            }
            continue;
        }
        starts[depth] = s;
        lens[depth] = len;
        depth++;
    }
    uint64_t total = abs ? 1 : 0;
    for (uint64_t k = 0; k < depth; k++) {
        total += lens[k] + (k + 1 < depth ? 1 : 0);
    }
    if (total == 0) total = 1; // "."
    int32_t st = kr_alloc_v1(ctx, frame, slot, total, 1);
    if (st != 0) {
        free(starts);
        free(lens);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    unsigned char *out = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
    if (depth == 0) {
        out[0] = abs ? '/' : '.';
    } else {
        uint64_t w = 0;
        if (abs) out[w++] = '/';
        for (uint64_t k = 0; k < depth; k++) {
            memcpy(out + w, p + starts[k], (size_t)lens[k]);
            w += lens[k];
            if (k + 1 < depth) out[w++] = '/';
        }
    }
    free(starts);
    free(lens);
    return 0;
}

int32_t kr_path_canonicalize_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                                int64_t *scalar_out, const unsigned char *phdr, uint64_t at) {
    if (!phdr || !scalar_out) return kr_fatal_v1(ctx);
    char *cpath = kr_cstr_path(phdr);
    if (!cpath) return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid path", at);
    char resolved[PATH_MAX];
    char *res = realpath(cpath, resolved);
    free(cpath);
    if (!res) return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "canonicalize failed", at);
    uint64_t len = (uint64_t)strlen(resolved);
    if (!kr_valid_utf8((const unsigned char *)resolved, len)) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid UTF-8", at);
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    if (len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, resolved, len);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_fs_two_path_op_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                             int64_t *scalar_out, const unsigned char *shdr,
                             const unsigned char *dhdr, int64_t kind, uint64_t at) {
    if (!shdr || !dhdr || !scalar_out) return kr_fatal_v1(ctx);
    char *src = kr_cstr_path(shdr);
    char *dst = kr_cstr_path(dhdr);
    if (!src || !dst) {
        free(src);
        free(dst);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid path", at);
    }
    if (kind == 0) {
        int rc = rename(src, dst);
        free(src);
        free(dst);
        if (rc != 0) return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "rename failed", at);
        scalar_out[0] = 0;
        scalar_out[1] = 0;
        return 0;
    }
    FILE *in = fopen(src, "rb");
    free(src);
    if (!in) {
        free(dst);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "copy open source failed", at);
    }
    FILE *out = fopen(dst, "wb");
    free(dst);
    if (!out) {
        fclose(in);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "copy open destination failed", at);
    }
    unsigned char buf[16384];
    for (;;) {
        size_t got = fread(buf, 1, sizeof buf, in);
        if (got > 0) {
            size_t written = 0;
            int retries = 0;
            while (written < got) {
                size_t w = fwrite(buf + written, 1, got - written, out);
                if (w > 0) {
                    written += w;
                    retries = 0;
                } else if (errno == EINTR && retries < 16) {
                    clearerr(out);
                    retries++;
                } else {
                    fclose(in);
                    fclose(out);
                    return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "copy write failed", at);
                }
            }
        }
        if (got < sizeof buf) {
            if (ferror(in)) {
                fclose(in);
                fclose(out);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "copy read failed", at);
            }
            break;
        }
    }
    fclose(in);
    if (fflush(out) != 0 || fclose(out) != 0) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "copy close failed", at);
    }
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_process_output_full_v1(struct Context *ctx, struct Frame *frame,
                                  uint64_t slot_out, uint64_t slot_err,
                                  int64_t *scalar_out, const unsigned char *prog_hdr,
                                  void *args_list, uint64_t at) {
    if (!prog_hdr || !args_list || !scalar_out) return kr_fatal_v1(ctx);
    char *prog = kr_cstr_path(prog_hdr);
    if (!prog) return kr_set_io_err(ctx, frame, slot_out, scalar_out, 6, "invalid program name", at);

    void **lslots = kr_obj_ptrs(args_list);
    uint64_t argc = kr_obj_words(lslots[0])[0];
    if (argc > 4096) {
        free(prog);
        return kr_set_io_err(ctx, frame, slot_out, scalar_out, 5, "too many process arguments", at);
    }
    char **argv = (char **)calloc((size_t)(argc + 2), sizeof(char *));
    if (!argv) {
        free(prog);
        return kr_fail_v1(ctx, 4, at);
    }
    argv[0] = prog;
    void **refs = lslots[2] ? kr_obj_ptrs(lslots[2]) : NULL;
    for (uint64_t i = 0; i < argc; i++) {
        const unsigned char *ahdr = (const unsigned char *)refs[i];
        uint64_t alen = 0;
        memcpy(&alen, ahdr + 8, sizeof(uint64_t));
        const unsigned char *ap = ahdr + 16;
        if (alen > 65536 || memchr(ap, 0, alen) != NULL) {
            for (uint64_t j = 0; j <= i; j++) free(argv[j]);
            free(argv);
            return kr_set_io_err(ctx, frame, slot_out, scalar_out, 6, "invalid process argument", at);
        }
        char *copy = (char *)malloc((size_t)alen + 1);
        if (!copy) {
            for (uint64_t j = 0; j <= i; j++) free(argv[j]);
            free(argv);
            return kr_fail_v1(ctx, 4, at);
        }
        if (alen > 0) memcpy(copy, ap, (size_t)alen);
        copy[alen] = '\0';
        argv[i + 1] = copy;
    }
    argv[argc + 1] = NULL;

    int out_pipe[2] = {-1, -1};
    int err_pipe[2] = {-1, -1};
    if (pipe(out_pipe) != 0 || pipe(err_pipe) != 0) {
        if (out_pipe[0] >= 0) { close(out_pipe[0]); close(out_pipe[1]); }
        if (err_pipe[0] >= 0) { close(err_pipe[0]); close(err_pipe[1]); }
        for (uint64_t j = 0; j <= argc; j++) free(argv[j]);
        free(argv);
        return kr_set_io_err(ctx, frame, slot_out, scalar_out, 3, "pipe failed", at);
    }

    fflush(stdout);
    fflush(stderr);
    pid_t pid = fork();
    if (pid < 0) {
        close(out_pipe[0]); close(out_pipe[1]);
        close(err_pipe[0]); close(err_pipe[1]);
        for (uint64_t j = 0; j <= argc; j++) free(argv[j]);
        free(argv);
        return kr_set_io_err(ctx, frame, slot_out, scalar_out, 3, "fork failed", at);
    }
    if (pid == 0) {
        close(out_pipe[0]);
        close(err_pipe[0]);
        if (dup2(out_pipe[1], STDOUT_FILENO) < 0) _exit(126);
        if (dup2(err_pipe[1], STDERR_FILENO) < 0) _exit(126);
        close(out_pipe[1]);
        close(err_pipe[1]);
        execvp(argv[0], argv);
        _exit(127);
    }

    for (uint64_t j = 0; j <= argc; j++) free(argv[j]);
    free(argv);
    close(out_pipe[1]);
    close(err_pipe[1]);

    const size_t max_bytes = 4 * 1024 * 1024;
    unsigned char *bufs[2] = {(unsigned char *)malloc(4096), (unsigned char *)malloc(4096)};
    size_t caps[2] = {4096, 4096};
    size_t lens[2] = {0, 0};
    int fds[2] = {out_pipe[0], err_pipe[0]};
    int open_cnt = 2;
    int read_err = (!bufs[0] || !bufs[1]) ? 1 : 0;
    int too_long = 0;

    while (open_cnt > 0) {
        struct pollfd pfds[2];
        int map[2];
        int n = 0;
        for (int k = 0; k < 2; k++) {
            if (fds[k] >= 0) {
                pfds[n].fd = fds[k];
                pfds[n].events = POLLIN;
                pfds[n].revents = 0;
                map[n] = k;
                n++;
            }
        }
        int pr = poll(pfds, (nfds_t)n, -1);
        if (pr < 0) {
            if (errno == EINTR) continue;
            read_err = 1;
            break;
        }
        for (int j = 0; j < n; j++) {
            int k = map[j];
            if (pfds[j].revents & (POLLIN | POLLHUP | POLLERR)) {
                unsigned char tmp[4096];
                ssize_t got = read(fds[k], tmp, sizeof tmp);
                if (got > 0) {
                    if (!read_err && !too_long) {
                        if (lens[k] + (size_t)got > max_bytes) {
                            too_long = 1;
                        } else {
                            while (lens[k] + (size_t)got > caps[k]) {
                                size_t next = caps[k] * 2;
                                if (next > max_bytes) next = max_bytes;
                                unsigned char *nb = (unsigned char *)realloc(bufs[k], next);
                                if (!nb) { read_err = 1; break; }
                                bufs[k] = nb;
                                caps[k] = next;
                            }
                            if (!read_err) {
                                memcpy(bufs[k] + lens[k], tmp, (size_t)got);
                                lens[k] += (size_t)got;
                            }
                        }
                    }
                } else if (got == 0 || (got < 0 && errno != EINTR)) {
                    if (got < 0) read_err = 1;
                    close(fds[k]);
                    fds[k] = -1;
                    open_cnt--;
                }
            }
        }
    }
    if (fds[0] >= 0) close(fds[0]);
    if (fds[1] >= 0) close(fds[1]);

    int wstatus = 0;
    while (waitpid(pid, &wstatus, 0) < 0) {
        if (errno != EINTR) {
            free(bufs[0]);
            free(bufs[1]);
            return kr_set_io_err(ctx, frame, slot_out, scalar_out, 3, "waitpid failed", at);
        }
    }
    int64_t code = WIFEXITED(wstatus) ? (int64_t)WEXITSTATUS(wstatus)
                   : WIFSIGNALED(wstatus) ? (int64_t)(128 + WTERMSIG(wstatus))
                                          : -1;

    if (too_long || read_err ||
        !kr_valid_utf8(bufs[0], (uint64_t)lens[0]) ||
        !kr_valid_utf8(bufs[1], (uint64_t)lens[1])) {
        int64_t ec = too_long ? 5 : (read_err ? 3 : 4);
        const char *em = too_long ? "process output too large" : (read_err ? "process read failed" : "invalid UTF-8");
        free(bufs[0]);
        free(bufs[1]);
        return kr_set_io_err(ctx, frame, slot_out, scalar_out, ec, em, at);
    }

    int32_t st = kr_alloc_v1(ctx, frame, slot_out, (uint64_t)lens[0], 1);
    if (st != 0) {
        free(bufs[0]);
        free(bufs[1]);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    if (lens[0] > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot_out] + 16, bufs[0], lens[0]);

    st = kr_alloc_v1(ctx, frame, slot_err, (uint64_t)lens[1], 1);
    if (st != 0) {
        free(bufs[0]);
        free(bufs[1]);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    if (lens[1] > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot_err] + 16, bufs[1], lens[1]);

    free(bufs[0]);
    free(bufs[1]);
    scalar_out[0] = 0;
    scalar_out[1] = code;
    return 0;
}

static uint64_t kr_hash_seed = 0;

static uint64_t kr_get_hash_seed(void) {
    if (kr_hash_seed == 0) {
        kr_hash_seed = kr_rand_u64() | UINT64_C(0x9e3779b97f4a7c15);
    }
    return kr_hash_seed;
}

static uint64_t kr_hash_key(int64_t key_is_str, uint64_t kval) {
    uint64_t seed = kr_get_hash_seed();
    if (!key_is_str) {
        uint64_t x = kval ^ seed;
        x = (x ^ (x >> 30)) * UINT64_C(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)) * UINT64_C(0x94d049bb133111eb);
        return x ^ (x >> 31);
    }
    const unsigned char *hdr = (const unsigned char *)(uintptr_t)kval;
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    const unsigned char *p = hdr + 16;
    uint64_t h = UINT64_C(14695981039346656037) ^ seed;
    for (uint64_t i = 0; i < len; i++) {
        h ^= (uint64_t)p[i];
        h *= UINT64_C(1099511628211);
    }
    return h ^ (h >> 33);
}

static int kr_key_eq(int64_t key_is_str, uint64_t a, uint64_t b) {
    if (!key_is_str) return a == b;
    const unsigned char *sa = (const unsigned char *)(uintptr_t)a;
    const unsigned char *sb = (const unsigned char *)(uintptr_t)b;
    uint64_t la = 0, lb = 0;
    memcpy(&la, sa + 8, sizeof(uint64_t));
    memcpy(&lb, sb + 8, sizeof(uint64_t));
    return kr_equal_v1(sa + 16, la, sb + 16, lb);
}

int32_t kr_map_new_v1(struct Context *ctx, struct Frame *frame, uint64_t slot, uint64_t at) {
    int32_t st = kr_alloc_refs_v1(ctx, frame, slot, 6);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    void *hdr = kr_frame_slots(frame)[slot];
    struct {
        struct Frame hdr;
        void *slots[1];
    } local;
    local.slots[0] = NULL;
    if (kr_enter_v1(ctx, &local.hdr, 1) != 0) return kr_fatal_v1(ctx);
    st = kr_alloc_v1(ctx, &local.hdr, 0, 24, 8);
    if (st != 0) {
        if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    uint64_t *m = kr_obj_words(local.slots[0]);
    m[0] = 0; // len
    m[1] = 0; // cap
    m[2] = 0; // used (occupied + tombstones)
    void **slots = kr_obj_ptrs(hdr);
    slots[0] = local.slots[0];
    for (int i = 1; i < 6; i++) slots[i] = NULL;
    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
    return 0;
}

int64_t kr_map_len_v1(void *hdr) {
    void **slots = kr_obj_ptrs(hdr);
    return (int64_t)kr_obj_words(slots[0])[0];
}

int32_t kr_map_clear_v1(void *hdr, int64_t key_is_str, uint64_t v_mw) {
    void **slots = kr_obj_ptrs(hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    uint64_t cap = m[1];
    if (cap > 0) {
        memset((unsigned char *)slots[1] + 16, 0, (size_t)cap);
        if (key_is_str && slots[3]) memset(kr_obj_ptrs(slots[3]), 0, (size_t)(cap * 8));
        if (v_mw > 0 && slots[5]) memset(kr_obj_ptrs(slots[5]), 0, (size_t)(cap * v_mw * 8));
    }
    m[0] = 0;
    m[2] = 0;
    return 0;
}

static int32_t kr_map_rehash(struct Context *ctx, void *hdr, int64_t key_is_str,
                             uint64_t v_sw, uint64_t v_mw, uint64_t new_cap, uint64_t at) {
    if (new_cap == 0 || new_cap > (UINT64_C(1) << 24)) return kr_fail_v1(ctx, 4, at);
    if (v_sw > 0 && new_cap > (UINT64_MAX / 8) / v_sw) return kr_fail_v1(ctx, 4, at);
    if (v_mw > 0 && new_cap > (UINT64_MAX / 8) / v_mw) return kr_fail_v1(ctx, 4, at);

    struct {
        struct Frame hdr;
        void *slots[5];
    } local;
    for (int i = 0; i < 5; i++) local.slots[i] = NULL;
    if (kr_enter_v1(ctx, &local.hdr, 5) != 0) return kr_fatal_v1(ctx);

    int32_t st = kr_alloc_v1(ctx, &local.hdr, 0, new_cap, 1); // states
    if (st != 0) goto oom;
    memset((unsigned char *)local.slots[0] + 16, 0, (size_t)new_cap);

    if (key_is_str) {
        st = kr_alloc_refs_v1(ctx, &local.hdr, 2, new_cap);
        if (st != 0) goto oom;
    } else {
        st = kr_alloc_v1(ctx, &local.hdr, 1, new_cap * 8, 8);
        if (st != 0) goto oom;
    }
    if (v_sw > 0) {
        st = kr_alloc_v1(ctx, &local.hdr, 3, new_cap * v_sw * 8, 8);
        if (st != 0) goto oom;
    }
    if (v_mw > 0) {
        st = kr_alloc_refs_v1(ctx, &local.hdr, 4, new_cap * v_mw);
        if (st != 0) goto oom;
    }

    void **old_slots = kr_obj_ptrs(hdr);
    uint64_t *m = kr_obj_words(old_slots[0]);
    uint64_t old_cap = m[1];
    unsigned char *new_states = (unsigned char *)local.slots[0] + 16;
    uint64_t mask = new_cap - 1;
    uint64_t live = 0;

    if (old_cap > 0) {
        unsigned char *old_states = (unsigned char *)old_slots[1] + 16;
        for (uint64_t i = 0; i < old_cap; i++) {
            if (old_states[i] != 1) continue;
            uint64_t kval = key_is_str
                ? (uint64_t)(uintptr_t)kr_obj_ptrs(old_slots[3])[i]
                : kr_obj_words(old_slots[2])[i];
            uint64_t idx = kr_hash_key(key_is_str, kval) & mask;
            while (new_states[idx] == 1) idx = (idx + 1) & mask;
            new_states[idx] = 1;
            if (key_is_str) {
                kr_obj_ptrs(local.slots[2])[idx] = (void *)(uintptr_t)kval;
            } else {
                kr_obj_words(local.slots[1])[idx] = kval;
            }
            if (v_sw > 0) {
                memcpy(kr_obj_words(local.slots[3]) + idx * v_sw,
                       kr_obj_words(old_slots[4]) + i * v_sw, (size_t)(v_sw * 8));
            }
            if (v_mw > 0) {
                memcpy(kr_obj_ptrs(local.slots[4]) + idx * v_mw,
                       kr_obj_ptrs(old_slots[5]) + i * v_mw, (size_t)(v_mw * 8));
            }
            live++;
        }
    }

    old_slots[1] = local.slots[0];
    old_slots[2] = local.slots[1];
    old_slots[3] = local.slots[2];
    old_slots[4] = local.slots[3];
    old_slots[5] = local.slots[4];
    m[0] = live;
    m[1] = new_cap;
    m[2] = live;
    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
    return 0;

oom:
    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
    return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
}

static int64_t kr_map_find_slot(void *hdr, int64_t key_is_str, uint64_t kval) {
    void **slots = kr_obj_ptrs(hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    uint64_t cap = m[1];
    if (cap == 0) return -1;
    unsigned char *states = (unsigned char *)slots[1] + 16;
    uint64_t mask = cap - 1;
    uint64_t idx = kr_hash_key(key_is_str, kval) & mask;
    for (uint64_t step = 0; step < cap; step++) {
        unsigned char s = states[idx];
        if (s == 0) return -1;
        if (s == 1) {
            uint64_t cur = key_is_str
                ? (uint64_t)(uintptr_t)kr_obj_ptrs(slots[3])[idx]
                : kr_obj_words(slots[2])[idx];
            if (kr_key_eq(key_is_str, cur, kval)) return (int64_t)idx;
        }
        idx = (idx + 1) & mask;
    }
    return -1;
}

int32_t kr_map_contains_v1(void *hdr, int64_t key_is_str, uint64_t kval) {
    return kr_map_find_slot(hdr, key_is_str, kval) >= 0 ? 1 : 0;
}

int32_t kr_map_insert_v1(struct Context *ctx, void *hdr, int64_t key_is_str, uint64_t kval,
                         uint64_t v_sw, uint64_t v_mw, const void *vs, const void *vm,
                         int64_t *inserted_out, uint64_t at) {
    void **slots = kr_obj_ptrs(hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    if (m[1] == 0 || (m[2] + 1) * 10 >= m[1] * 7) {
        uint64_t next_cap = m[1] == 0 ? 8 : (m[0] * 2 >= m[1] ? m[1] * 2 : m[1]);
        int32_t st = kr_map_rehash(ctx, hdr, key_is_str, v_sw, v_mw, next_cap, at);
        if (st != 0) return st;
        slots = kr_obj_ptrs(hdr);
        m = kr_obj_words(slots[0]);
    }
    uint64_t cap = m[1];
    unsigned char *states = (unsigned char *)slots[1] + 16;
    uint64_t mask = cap - 1;
    uint64_t idx = kr_hash_key(key_is_str, kval) & mask;
    int64_t first_tomb = -1;
    for (;;) {
        unsigned char s = states[idx];
        if (s == 0) {
            uint64_t target = first_tomb >= 0 ? (uint64_t)first_tomb : idx;
            if (first_tomb < 0) m[2]++;
            states[target] = 1;
            if (key_is_str) {
                kr_obj_ptrs(slots[3])[target] = (void *)(uintptr_t)kval;
            } else {
                kr_obj_words(slots[2])[target] = kval;
            }
            if (v_sw > 0) memcpy(kr_obj_words(slots[4]) + target * v_sw, vs, (size_t)(v_sw * 8));
            if (v_mw > 0) memcpy(kr_obj_ptrs(slots[5]) + target * v_mw, vm, (size_t)(v_mw * 8));
            m[0]++;
            if (inserted_out) *inserted_out = 1;
            return 0;
        }
        if (s == 1) {
            uint64_t cur = key_is_str
                ? (uint64_t)(uintptr_t)kr_obj_ptrs(slots[3])[idx]
                : kr_obj_words(slots[2])[idx];
            if (kr_key_eq(key_is_str, cur, kval)) {
                if (v_sw > 0) memcpy(kr_obj_words(slots[4]) + idx * v_sw, vs, (size_t)(v_sw * 8));
                if (v_mw > 0) memcpy(kr_obj_ptrs(slots[5]) + idx * v_mw, vm, (size_t)(v_mw * 8));
                if (inserted_out) *inserted_out = 0;
                return 0;
            }
        } else if (first_tomb < 0) {
            first_tomb = (int64_t)idx;
        }
        idx = (idx + 1) & mask;
    }
}

int32_t kr_map_get_v1(void *hdr, int64_t key_is_str, uint64_t kval,
                      uint64_t v_sw, uint64_t v_mw, void *vs_dst, void *vm_dst) {
    int64_t idx = kr_map_find_slot(hdr, key_is_str, kval);
    if (idx < 0) return 0;
    void **slots = kr_obj_ptrs(hdr);
    uint64_t i = (uint64_t)idx;
    if (v_sw > 0) memcpy(vs_dst, kr_obj_words(slots[4]) + i * v_sw, (size_t)(v_sw * 8));
    if (v_mw > 0) memcpy(vm_dst, kr_obj_ptrs(slots[5]) + i * v_mw, (size_t)(v_mw * 8));
    return 1;
}

int32_t kr_map_remove_v1(void *hdr, int64_t key_is_str, uint64_t kval,
                         uint64_t v_sw, uint64_t v_mw, void *vs_dst, void *vm_dst) {
    int64_t idx = kr_map_find_slot(hdr, key_is_str, kval);
    if (idx < 0) return 0;
    void **slots = kr_obj_ptrs(hdr);
    uint64_t *m = kr_obj_words(slots[0]);
    unsigned char *states = (unsigned char *)slots[1] + 16;
    uint64_t i = (uint64_t)idx;
    if (v_sw > 0 && vs_dst) memcpy(vs_dst, kr_obj_words(slots[4]) + i * v_sw, (size_t)(v_sw * 8));
    if (v_mw > 0 && vm_dst) memcpy(vm_dst, kr_obj_ptrs(slots[5]) + i * v_mw, (size_t)(v_mw * 8));
    states[i] = 2; // tombstone
    if (key_is_str) kr_obj_ptrs(slots[3])[i] = NULL;
    if (v_mw > 0) memset(kr_obj_ptrs(slots[5]) + i * v_mw, 0, (size_t)(v_mw * 8));
    m[0]--;
    return 1;
}

int32_t kr_map_keys_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                       void *hdr, int64_t key_is_str, uint64_t at) {
    struct {
        struct Frame hdr;
        void *slots[1];
    } local;
    local.slots[0] = NULL;
    if (kr_enter_v1(ctx, &local.hdr, 1) != 0) return kr_fatal_v1(ctx);
    int32_t st = kr_list_new_v1(ctx, &local.hdr, 0, at);
    if (st != 0) {
        if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
        return st;
    }
    void **slots = kr_obj_ptrs(hdr);
    uint64_t cap = kr_obj_words(slots[0])[1];
    if (cap > 0) {
        unsigned char *states = (unsigned char *)slots[1] + 16;
        for (uint64_t i = 0; i < cap; i++) {
            if (states[i] != 1) continue;
            if (key_is_str) {
                void *kptr = kr_obj_ptrs(slots[3])[i];
                st = kr_list_push_v1(ctx, local.slots[0], 0, 1, NULL, &kptr, at);
            } else {
                uint64_t kw = kr_obj_words(slots[2])[i];
                st = kr_list_push_v1(ctx, local.slots[0], 1, 0, &kw, NULL, at);
            }
            if (st != 0) {
                if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
                return st;
            }
        }
    }
    kr_frame_slots(frame)[slot] = local.slots[0];
    if (kr_leave_v1(ctx, &local.hdr) != 0) return kr_fatal_v1(ctx);
    return 0;
}

// Cryptographic randomness via Linux getrandom(2). NEVER falls back to weak PRNG.
static int kr_getrandom_exact(unsigned char *buf, size_t len) {
    size_t got = 0;
    int retries = 0;
    while (got < len) {
        ssize_t r = getrandom(buf + got, len - got, 0);
        if (r > 0) {
            got += (size_t)r;
            retries = 0;
        } else if (r < 0 && errno == EINTR && retries < 32) {
            retries++;
        } else {
            return -1;
        }
    }
    return 0;
}

int32_t kr_crypto_bytes_hex_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                               int64_t *scalar_out, int64_t n, uint64_t at) {
    if (!scalar_out) return kr_fatal_v1(ctx);
    if (n < 0 || n > 65536) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid random byte count", at);
    }
    uint64_t count = (uint64_t)n;
    unsigned char *raw = count > 0 ? (unsigned char *)malloc((size_t)count) : NULL;
    if (count > 0 && !raw) return kr_fail_v1(ctx, 4, at);
    if (count > 0 && kr_getrandom_exact(raw, (size_t)count) != 0) {
        free(raw);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "getrandom failed", at);
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, count * 2, 1);
    if (st != 0) {
        free(raw);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    static const char hex[] = "0123456789abcdef";
    unsigned char *out = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
    for (uint64_t i = 0; i < count; i++) {
        out[i * 2] = (unsigned char)hex[(raw[i] >> 4) & 0xF];
        out[i * 2 + 1] = (unsigned char)hex[raw[i] & 0xF];
    }
    free(raw);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_crypto_int_range_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                               int64_t *scalar_out, int64_t lo, int64_t hi, uint64_t at) {
    if (!scalar_out) return kr_fatal_v1(ctx);
    if (lo >= hi) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid random range", at);
    }
    uint64_t span = (uint64_t)hi - (uint64_t)lo;
    uint64_t limit = UINT64_MAX - (UINT64_MAX % span);
    uint64_t r = 0;
    for (;;) {
        if (kr_getrandom_exact((unsigned char *)&r, sizeof r) != 0) {
            return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "getrandom failed", at);
        }
        if (r < limit) break;
    }
    scalar_out[0] = 0;
    scalar_out[1] = (int64_t)((uint64_t)lo + (r % span));
    return 0;
}

#define KR_BRIDGE_ABI_V1 1u
#define KR_BRIDGE_MAX_LIBS 64

// Platform dynamic library abstraction (POSIX dlopen/dlsym/dlclose; isolated here
// so a future Windows port only replaces these 3 helpers with LoadLibraryW/GetProcAddress/FreeLibrary).
static void *kr_dynlib_open(const char *path) { return dlopen(path, RTLD_NOW | RTLD_LOCAL); }
static void *kr_dynlib_sym(void *dl, const char *name) { return dlsym(dl, name); }
static void kr_dynlib_close(void *dl) { if (dl) dlclose(dl); }

typedef uint32_t (*kr_bridge_abi_fn)(void);
typedef int64_t (*kr_bridge_active_fn)(void);
typedef int32_t (*kr_bridge_call_fn)(
    const unsigned char *op_ptr, uint64_t op_len,
    int64_t handle, int64_t arg_i64, uint64_t arg_f64_bits,
    const unsigned char *str_ptr, uint64_t str_len,
    int64_t *out_i64, uint64_t *out_f64_bits,
    unsigned char **out_buf_ptr, uint64_t *out_buf_len,
    unsigned char **err_buf_ptr, uint64_t *err_buf_len);
typedef void (*kr_bridge_free_fn)(unsigned char *ptr, uint64_t len);

struct KrBridgeLib {
    void *dl;
    uint32_t gen;
    uint32_t active_calls;
    kr_bridge_call_fn call;
    kr_bridge_free_fn free_buf;
    kr_bridge_active_fn active_handles;
};

static pthread_mutex_t kr_bridge_mu = PTHREAD_MUTEX_INITIALIZER;
static struct KrBridgeLib kr_bridge_libs[KR_BRIDGE_MAX_LIBS];

// Caller MUST hold `kr_bridge_mu`.
static struct KrBridgeLib *kr_bridge_lookup_locked(int64_t id) {
    if (id <= 0) return NULL;
    uint64_t u = (uint64_t)id;
    uint64_t idx = (u & 0xFFu) - 1u;
    uint32_t gen = (uint32_t)(u >> 8);
    if (idx >= KR_BRIDGE_MAX_LIBS) return NULL;
    if (kr_bridge_libs[idx].dl == NULL || kr_bridge_libs[idx].gen != gen) return NULL;
    return &kr_bridge_libs[idx];
}

int32_t kr_bridge_open_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                          int64_t *scalar_out, const unsigned char *phdr, uint64_t at) {
    if (!phdr || !scalar_out) return kr_fatal_v1(ctx);
    char *cpath = kr_cstr_path(phdr);
    if (!cpath) return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid bridge library path", at);

    void *dl = kr_dynlib_open(cpath);
    free(cpath);
    if (!dl) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "bridge dlopen failed", at);
    }

    kr_bridge_abi_fn abi_fn = NULL;
    kr_bridge_call_fn call_fn = NULL;
    kr_bridge_free_fn free_fn = NULL;
    kr_bridge_active_fn active_fn = NULL;
    void *s_abi = kr_dynlib_sym(dl, "kr_bridge_abi_version");
    void *s_call = kr_dynlib_sym(dl, "kr_bridge_call");
    void *s_free = kr_dynlib_sym(dl, "kr_bridge_free_buf");
    void *s_active = kr_dynlib_sym(dl, "kr_bridge_active_handles");
    memcpy(&abi_fn, &s_abi, sizeof abi_fn);
    memcpy(&call_fn, &s_call, sizeof call_fn);
    memcpy(&free_fn, &s_free, sizeof free_fn);
    if (s_active) memcpy(&active_fn, &s_active, sizeof active_fn);
    if (!abi_fn || !call_fn || !free_fn) {
        kr_dynlib_close(dl);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 7, "bridge missing required v1 symbols", at);
    }
    uint32_t ver = abi_fn();
    if (ver != KR_BRIDGE_ABI_V1) {
        kr_dynlib_close(dl);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 7, "bridge ABI version mismatch", at);
    }

    pthread_mutex_lock(&kr_bridge_mu);
    int free_idx = -1;
    for (int i = 0; i < KR_BRIDGE_MAX_LIBS; i++) {
        if (kr_bridge_libs[i].dl == NULL && kr_bridge_libs[i].active_calls == 0
            && kr_bridge_libs[i].gen < UINT32_MAX) {
            free_idx = i;
            break;
        }
    }
    if (free_idx < 0) {
        pthread_mutex_unlock(&kr_bridge_mu);
        kr_dynlib_close(dl);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 5, "bridge library table full", at);
    }

    uint32_t gen = kr_bridge_libs[free_idx].gen + 1u;
    kr_bridge_libs[free_idx].dl = dl;
    kr_bridge_libs[free_idx].gen = gen;
    kr_bridge_libs[free_idx].active_calls = 0;
    kr_bridge_libs[free_idx].call = call_fn;
    kr_bridge_libs[free_idx].free_buf = free_fn;
    kr_bridge_libs[free_idx].active_handles = active_fn;
    pthread_mutex_unlock(&kr_bridge_mu);

    scalar_out[0] = 0;
    scalar_out[1] = (int64_t)(((uint64_t)gen << 8) | (uint64_t)(free_idx + 1));
    return 0;
}

int32_t kr_bridge_close_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                           int64_t *scalar_out, int64_t id, uint64_t at) {
    if (!scalar_out) return kr_fatal_v1(ctx);
    pthread_mutex_lock(&kr_bridge_mu);
    struct KrBridgeLib *lib = kr_bridge_lookup_locked(id);
    if (!lib) {
        pthread_mutex_unlock(&kr_bridge_mu);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid or closed bridge handle", at);
    }
    if (lib->active_calls > 0) {
        pthread_mutex_unlock(&kr_bridge_mu);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 5, "cannot unload bridge while calls are active", at);
    }
    if (lib->active_handles != NULL) {
        int64_t live = lib->active_handles();
        if (live != 0) {
            pthread_mutex_unlock(&kr_bridge_mu);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 5, "cannot unload bridge while native handles or workers are active", at);
        }
    }
    void *dl = lib->dl;
    lib->dl = NULL;
    lib->call = NULL;
    lib->free_buf = NULL;
    lib->active_handles = NULL;
    pthread_mutex_unlock(&kr_bridge_mu);

    kr_dynlib_close(dl);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_bridge_call_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                          int64_t *scalar_out, int64_t lib_id,
                          const unsigned char *op_hdr, int64_t handle,
                          int64_t arg_num, const unsigned char *str_hdr,
                          int64_t kind, uint64_t at) {
    if (!op_hdr || !str_hdr || !scalar_out) return kr_fatal_v1(ctx);
    pthread_mutex_lock(&kr_bridge_mu);
    struct KrBridgeLib *lib = kr_bridge_lookup_locked(lib_id);
    if (!lib) {
        pthread_mutex_unlock(&kr_bridge_mu);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid or closed bridge handle", at);
    }
    lib->active_calls += 1u;
    kr_bridge_call_fn call_fn = lib->call;
    kr_bridge_free_fn free_fn = lib->free_buf;
    pthread_mutex_unlock(&kr_bridge_mu);

    uint64_t op_len = 0, str_len = 0;
    memcpy(&op_len, op_hdr + 8, sizeof(uint64_t));
    memcpy(&str_len, str_hdr + 8, sizeof(uint64_t));
    const unsigned char *op_ptr = op_hdr + 16;
    const unsigned char *str_ptr = str_hdr + 16;

    int64_t out_i64 = 0;
    uint64_t out_f64_bits = 0;
    unsigned char *out_buf = NULL;
    uint64_t out_len = 0;
    unsigned char *err_buf = NULL;
    uint64_t err_len = 0;

    int64_t a_i64 = (kind == 1) ? 0 : arg_num;
    uint64_t a_f64 = (kind == 1) ? (uint64_t)arg_num : 0;

    int32_t rc = call_fn(
        op_ptr, op_len, handle, a_i64, a_f64, str_ptr, str_len,
        &out_i64, &out_f64_bits, &out_buf, &out_len, &err_buf, &err_len);

    int32_t result_status = 0;
    if (rc != 0) {
        if (out_buf) free_fn(out_buf, out_len);
        int64_t code = (rc == -2) ? 8 : 3;
        if (err_buf && err_len > 0 && err_len <= 4096 && kr_valid_utf8(err_buf, err_len)) {
            int32_t st = kr_alloc_v1(ctx, frame, slot, err_len, 1);
            if (st != 0) {
                free_fn(err_buf, err_len);
                result_status = st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
            } else {
                memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, err_buf, (size_t)err_len);
                free_fn(err_buf, err_len);
                scalar_out[0] = 1;
                scalar_out[1] = code;
                result_status = 0;
            }
        } else {
            if (err_buf) free_fn(err_buf, err_len);
            result_status = kr_set_io_err(ctx, frame, slot, scalar_out, code,
                                 rc == -2 ? "rust panic caught at bridge boundary" : "bridge call failed", at);
        }
    } else {
        if (err_buf) free_fn(err_buf, err_len);

        if (kind == 0) {
            if (out_buf) free_fn(out_buf, out_len);
            scalar_out[0] = 0;
            scalar_out[1] = out_i64;
        } else if (kind == 1) {
            if (out_buf) free_fn(out_buf, out_len);
            scalar_out[0] = 0;
            memcpy(&scalar_out[1], &out_f64_bits, sizeof(uint64_t));
        } else if (kind == 2) {
            if (out_buf) free_fn(out_buf, out_len);
            scalar_out[0] = 0;
            scalar_out[1] = out_i64 != 0 ? 1 : 0;
        } else if (kind == 3) {
            const uint64_t max_bytes = UINT64_C(4) * 1024 * 1024;
            if (out_len > max_bytes) {
                if (out_buf) free_fn(out_buf, out_len);
                result_status = kr_set_io_err(ctx, frame, slot, scalar_out, 5, "bridge string exceeds 4 MiB", at);
            } else if (out_len > 0 && (!out_buf || !kr_valid_utf8(out_buf, out_len))) {
                if (out_buf) free_fn(out_buf, out_len);
                result_status = kr_set_io_err(ctx, frame, slot, scalar_out, 4, "bridge returned invalid UTF-8", at);
            } else {
                int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
                if (st != 0) {
                    if (out_buf) free_fn(out_buf, out_len);
                    result_status = st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
                } else {
                    if (out_len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, out_buf, (size_t)out_len);
                    if (out_buf) free_fn(out_buf, out_len);
                    scalar_out[0] = 0;
                    scalar_out[1] = 0;
                }
            }
        } else if (kind == 4) {
            // kind == 4: binary buffer -> lowercase hex UTF-8 string (max 2 MiB raw -> 4 MiB hex)
            const uint64_t max_raw = UINT64_C(2) * 1024 * 1024;
            if (out_len > max_raw) {
                if (out_buf) free_fn(out_buf, out_len);
                result_status = kr_set_io_err(ctx, frame, slot, scalar_out, 5, "bridge buffer exceeds 2 MiB", at);
            } else if (out_len > 0 && !out_buf) {
                result_status = kr_set_io_err(ctx, frame, slot, scalar_out, 4, "bridge returned null buffer", at);
            } else {
                int32_t st = kr_alloc_v1(ctx, frame, slot, out_len * 2, 1);
                if (st != 0) {
                    if (out_buf) free_fn(out_buf, out_len);
                    result_status = st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
                } else {
                    static const char hex[] = "0123456789abcdef";
                    unsigned char *dst = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
                    for (uint64_t i = 0; i < out_len; i++) {
                        dst[i * 2] = (unsigned char)hex[(out_buf[i] >> 4) & 0xF];
                        dst[i * 2 + 1] = (unsigned char)hex[out_buf[i] & 0xF];
                    }
                    if (out_buf) free_fn(out_buf, out_len);
                    scalar_out[0] = 0;
                    scalar_out[1] = 0;
                }
            }
        } else {
            // kind == 5: raw binary Bytes directly (max 4 MiB, zero hex overhead)
            const uint64_t max_raw = UINT64_C(4) * 1024 * 1024;
            if (out_len > max_raw) {
                if (out_buf) free_fn(out_buf, out_len);
                result_status = kr_set_io_err(ctx, frame, slot, scalar_out, 5, "bridge Bytes exceeds 4 MiB", at);
            } else if (out_len > 0 && !out_buf) {
                result_status = kr_set_io_err(ctx, frame, slot, scalar_out, 4, "bridge returned null buffer", at);
            } else {
                int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
                if (st != 0) {
                    if (out_buf) free_fn(out_buf, out_len);
                    result_status = st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
                } else {
                    if (out_len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, out_buf, (size_t)out_len);
                    if (out_buf) free_fn(out_buf, out_len);
                    scalar_out[0] = 0;
                    scalar_out[1] = 0;
                }
            }
        }
    }

    pthread_mutex_lock(&kr_bridge_mu);
    lib->active_calls -= 1u;
    pthread_mutex_unlock(&kr_bridge_mu);
    return result_status;
}

// ============================================================================
// std.json — Strict RFC 8259 JSON validation, escaping, minification & lookup
// Limits: max input 4 MiB, max nesting depth 64.
// ============================================================================

#define KR_JSON_MAX_BYTES (UINT64_C(4) * 1024 * 1024)
#define KR_JSON_MAX_DEPTH 64

struct KrJsonBuf {
    unsigned char *data;
    size_t len;
    size_t cap;
};

static int kr_jbuf_push(struct KrJsonBuf *b, unsigned char c) {
    if (!b) return 1;
    if (b->len == b->cap) {
        size_t next = b->cap == 0 ? 64 : b->cap * 2;
        if (next > (size_t)KR_JSON_MAX_BYTES * 2) return 0;
        unsigned char *p = (unsigned char *)realloc(b->data, next);
        if (!p) return 0;
        b->data = p;
        b->cap = next;
    }
    b->data[b->len++] = c;
    return 1;
}

static int kr_jbuf_append(struct KrJsonBuf *b, const unsigned char *src, size_t n) {
    if (!b || n == 0) return 1;
    if (b->len + n > b->cap) {
        size_t next = b->cap == 0 ? 64 : b->cap;
        while (next < b->len + n) {
            if (next > (size_t)KR_JSON_MAX_BYTES * 2) return 0;
            next *= 2;
        }
        unsigned char *p = (unsigned char *)realloc(b->data, next);
        if (!p) return 0;
        b->data = p;
        b->cap = next;
    }
    memcpy(b->data + b->len, src, n);
    b->len += n;
    return 1;
}

static int kr_jbuf_push_utf8(struct KrJsonBuf *b, uint32_t cp) {
    if (!b) return 1;
    if (cp <= 0x7Fu) {
        return kr_jbuf_push(b, (unsigned char)cp);
    }
    if (cp <= 0x7FFu) {
        unsigned char tmp[2] = {
            (unsigned char)(0xC0u | (cp >> 6)),
            (unsigned char)(0x80u | (cp & 0x3Fu))
        };
        return kr_jbuf_append(b, tmp, 2);
    }
    if (cp <= 0xFFFFu) {
        unsigned char tmp[3] = {
            (unsigned char)(0xE0u | (cp >> 12)),
            (unsigned char)(0x80u | ((cp >> 6) & 0x3Fu)),
            (unsigned char)(0x80u | (cp & 0x3Fu))
        };
        return kr_jbuf_append(b, tmp, 3);
    }
    if (cp <= 0x10FFFFu) {
        unsigned char tmp[4] = {
            (unsigned char)(0xF0u | (cp >> 18)),
            (unsigned char)(0x80u | ((cp >> 12) & 0x3Fu)),
            (unsigned char)(0x80u | ((cp >> 6) & 0x3Fu)),
            (unsigned char)(0x80u | (cp & 0x3Fu))
        };
        return kr_jbuf_append(b, tmp, 4);
    }
    return 0;
}

struct KrJsonParser {
    const unsigned char *s;
    size_t len;
    size_t pos;
    int depth;
    const char *err;
};

static void kr_json_skip_ws(struct KrJsonParser *p) {
    while (p->pos < p->len) {
        unsigned char c = p->s[p->pos];
        if (c == ' ' || c == '\t' || c == '\n' || c == '\r') p->pos++;
        else break;
    }
}

static int kr_hex_val(unsigned char c) {
    if (c >= '0' && c <= '9') return (int)(c - '0');
    if (c >= 'a' && c <= 'f') return 10 + (int)(c - 'a');
    if (c >= 'A' && c <= 'F') return 10 + (int)(c - 'A');
    return -1;
}

static int kr_json_parse_hex4(struct KrJsonParser *p, uint32_t *out) {
    if (p->pos + 4 > p->len) { p->err = "truncated unicode escape"; return 0; }
    uint32_t v = 0;
    for (int i = 0; i < 4; i++) {
        int h = kr_hex_val(p->s[p->pos + (size_t)i]);
        if (h < 0) { p->err = "invalid unicode escape hex digit"; return 0; }
        v = (v << 4) | (uint32_t)h;
    }
    p->pos += 4;
    *out = v;
    return 1;
}

static int kr_json_parse_string(struct KrJsonParser *p, struct KrJsonBuf *raw_out, struct KrJsonBuf *decoded_out) {
    if (p->pos >= p->len || p->s[p->pos] != '"') { p->err = "expected string"; return 0; }
    if (!kr_jbuf_push(raw_out, '"')) { p->err = "allocation failed"; return 0; }
    p->pos++;
    while (p->pos < p->len) {
        unsigned char c = p->s[p->pos++];
        if (c == '"') {
            if (!kr_jbuf_push(raw_out, '"')) { p->err = "allocation failed"; return 0; }
            return 1;
        }
        if (c < 0x20u) { p->err = "unescaped control character in JSON string"; return 0; }
        if (c == '\\') {
            if (p->pos >= p->len) { p->err = "unterminated escape sequence"; return 0; }
            unsigned char e = p->s[p->pos++];
            if (!kr_jbuf_push(raw_out, '\\') || !kr_jbuf_push(raw_out, e)) { p->err = "allocation failed"; return 0; }
            switch (e) {
                case '"': if (!kr_jbuf_push(decoded_out, '"')) return 0; break;
                case '\\': if (!kr_jbuf_push(decoded_out, '\\')) return 0; break;
                case '/': if (!kr_jbuf_push(decoded_out, '/')) return 0; break;
                case 'b': if (!kr_jbuf_push(decoded_out, '\b')) return 0; break;
                case 'f': if (!kr_jbuf_push(decoded_out, '\f')) return 0; break;
                case 'n': if (!kr_jbuf_push(decoded_out, '\n')) return 0; break;
                case 'r': if (!kr_jbuf_push(decoded_out, '\r')) return 0; break;
                case 't': if (!kr_jbuf_push(decoded_out, '\t')) return 0; break;
                case 'u': {
                    size_t hex_start = p->pos;
                    uint32_t u1 = 0;
                    if (!kr_json_parse_hex4(p, &u1)) return 0;
                    if (!kr_jbuf_append(raw_out, p->s + hex_start, 4)) { p->err = "allocation failed"; return 0; }
                    if (u1 >= 0xD800u && u1 <= 0xDBFFu) {
                        if (p->pos + 2 > p->len || p->s[p->pos] != '\\' || p->s[p->pos + 1] != 'u') {
                            p->err = "unpaired high surrogate in JSON string";
                            return 0;
                        }
                        p->pos += 2;
                        size_t hex2_start = p->pos;
                        uint32_t u2 = 0;
                        if (!kr_json_parse_hex4(p, &u2)) return 0;
                        if (u2 < 0xDC00u || u2 > 0xDFFFu) {
                            p->err = "invalid low surrogate in JSON string";
                            return 0;
                        }
                        if (!kr_jbuf_append(raw_out, (const unsigned char *)"\\u", 2)
                            || !kr_jbuf_append(raw_out, p->s + hex2_start, 4)) {
                            p->err = "allocation failed";
                            return 0;
                        }
                        uint32_t cp = 0x10000u + (((u1 - 0xD800u) << 10) | (u2 - 0xDC00u));
                        if (!kr_jbuf_push_utf8(decoded_out, cp)) { p->err = "allocation failed"; return 0; }
                    } else if (u1 >= 0xDC00u && u1 <= 0xDFFFu) {
                        p->err = "unexpected low surrogate in JSON string";
                        return 0;
                    } else {
                        if (!kr_jbuf_push_utf8(decoded_out, u1)) { p->err = "allocation failed"; return 0; }
                    }
                    break;
                }
                default:
                    p->err = "invalid escape character in JSON string";
                    return 0;
            }
        } else {
            if (!kr_jbuf_push(raw_out, c) || !kr_jbuf_push(decoded_out, c)) {
                p->err = "allocation failed";
                return 0;
            }
        }
    }
    p->err = "unterminated JSON string";
    return 0;
}

static int kr_json_parse_number(struct KrJsonParser *p, struct KrJsonBuf *raw_out) {
    size_t start = p->pos;
    if (p->pos < p->len && p->s[p->pos] == '-') p->pos++;
    if (p->pos >= p->len) { p->err = "invalid JSON number"; return 0; }
    if (p->s[p->pos] == '0') {
        p->pos++;
    } else if (p->s[p->pos] >= '1' && p->s[p->pos] <= '9') {
        while (p->pos < p->len && p->s[p->pos] >= '0' && p->s[p->pos] <= '9') p->pos++;
    } else {
        p->err = "invalid JSON number";
        return 0;
    }
    if (p->pos < p->len && p->s[p->pos] == '.') {
        p->pos++;
        if (p->pos >= p->len || p->s[p->pos] < '0' || p->s[p->pos] > '9') {
            p->err = "invalid fractional JSON number";
            return 0;
        }
        while (p->pos < p->len && p->s[p->pos] >= '0' && p->s[p->pos] <= '9') p->pos++;
    }
    if (p->pos < p->len && (p->s[p->pos] == 'e' || p->s[p->pos] == 'E')) {
        p->pos++;
        if (p->pos < p->len && (p->s[p->pos] == '+' || p->s[p->pos] == '-')) p->pos++;
        if (p->pos >= p->len || p->s[p->pos] < '0' || p->s[p->pos] > '9') {
            p->err = "invalid exponent in JSON number";
            return 0;
        }
        while (p->pos < p->len && p->s[p->pos] >= '0' && p->s[p->pos] <= '9') p->pos++;
    }
    if (!kr_jbuf_append(raw_out, p->s + start, p->pos - start)) { p->err = "allocation failed"; return 0; }
    return 1;
}

static int kr_json_parse_value(struct KrJsonParser *p, struct KrJsonBuf *raw_out);

static int kr_json_parse_array(struct KrJsonParser *p, struct KrJsonBuf *raw_out) {
    if (p->depth >= KR_JSON_MAX_DEPTH) { p->err = "JSON nesting depth exceeds limit (64)"; return 0; }
    p->depth++;
    p->pos++; // '['
    if (!kr_jbuf_push(raw_out, '[')) { p->err = "allocation failed"; return 0; }
    kr_json_skip_ws(p);
    if (p->pos < p->len && p->s[p->pos] == ']') {
        p->pos++;
        p->depth--;
        if (!kr_jbuf_push(raw_out, ']')) { p->err = "allocation failed"; return 0; }
        return 1;
    }
    for (;;) {
        kr_json_skip_ws(p);
        if (!kr_json_parse_value(p, raw_out)) return 0;
        kr_json_skip_ws(p);
        if (p->pos < p->len && p->s[p->pos] == ',') {
            p->pos++;
            if (!kr_jbuf_push(raw_out, ',')) { p->err = "allocation failed"; return 0; }
            continue;
        }
        if (p->pos < p->len && p->s[p->pos] == ']') {
            p->pos++;
            p->depth--;
            if (!kr_jbuf_push(raw_out, ']')) { p->err = "allocation failed"; return 0; }
            return 1;
        }
        p->err = "expected ',' or ']' in JSON array";
        return 0;
    }
}

static int kr_json_parse_object(struct KrJsonParser *p, struct KrJsonBuf *raw_out) {
    if (p->depth >= KR_JSON_MAX_DEPTH) { p->err = "JSON nesting depth exceeds limit (64)"; return 0; }
    p->depth++;
    p->pos++; // '{'
    if (!kr_jbuf_push(raw_out, '{')) { p->err = "allocation failed"; return 0; }
    kr_json_skip_ws(p);
    if (p->pos < p->len && p->s[p->pos] == '}') {
        p->pos++;
        p->depth--;
        if (!kr_jbuf_push(raw_out, '}')) { p->err = "allocation failed"; return 0; }
        return 1;
    }
    for (;;) {
        kr_json_skip_ws(p);
        if (!kr_json_parse_string(p, raw_out, NULL)) return 0;
        kr_json_skip_ws(p);
        if (p->pos >= p->len || p->s[p->pos] != ':') { p->err = "expected ':' in JSON object"; return 0; }
        p->pos++;
        if (!kr_jbuf_push(raw_out, ':')) { p->err = "allocation failed"; return 0; }
        kr_json_skip_ws(p);
        if (!kr_json_parse_value(p, raw_out)) return 0;
        kr_json_skip_ws(p);
        if (p->pos < p->len && p->s[p->pos] == ',') {
            p->pos++;
            if (!kr_jbuf_push(raw_out, ',')) { p->err = "allocation failed"; return 0; }
            continue;
        }
        if (p->pos < p->len && p->s[p->pos] == '}') {
            p->pos++;
            p->depth--;
            if (!kr_jbuf_push(raw_out, '}')) { p->err = "allocation failed"; return 0; }
            return 1;
        }
        p->err = "expected ',' or '}' in JSON object";
        return 0;
    }
}

static int kr_json_parse_value(struct KrJsonParser *p, struct KrJsonBuf *raw_out) {
    kr_json_skip_ws(p);
    if (p->pos >= p->len) { p->err = "unexpected end of JSON"; return 0; }
    unsigned char c = p->s[p->pos];
    if (c == '"') return kr_json_parse_string(p, raw_out, NULL);
    if (c == '{') return kr_json_parse_object(p, raw_out);
    if (c == '[') return kr_json_parse_array(p, raw_out);
    if (c == '-' || (c >= '0' && c <= '9')) return kr_json_parse_number(p, raw_out);
    if (p->pos + 4 <= p->len && memcmp(p->s + p->pos, "true", 4) == 0) {
        p->pos += 4;
        return kr_jbuf_append(raw_out, (const unsigned char *)"true", 4);
    }
    if (p->pos + 5 <= p->len && memcmp(p->s + p->pos, "false", 5) == 0) {
        p->pos += 5;
        return kr_jbuf_append(raw_out, (const unsigned char *)"false", 5);
    }
    if (p->pos + 4 <= p->len && memcmp(p->s + p->pos, "null", 4) == 0) {
        p->pos += 4;
        return kr_jbuf_append(raw_out, (const unsigned char *)"null", 4);
    }
    p->err = "unexpected token in JSON";
    return 0;
}

int32_t kr_json_is_valid_v1(const unsigned char *hdr) {
    if (!hdr) return 0;
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    if (len == 0 || len > KR_JSON_MAX_BYTES) return 0;
    struct KrJsonParser p = { hdr + 16, (size_t)len, 0, 0, NULL };
    if (!kr_json_parse_value(&p, NULL)) return 0;
    kr_json_skip_ws(&p);
    return p.pos == p.len ? 1 : 0;
}

int32_t kr_json_escape_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                          const unsigned char *hdr, uint64_t at) {
    if (!hdr) return kr_fatal_v1(ctx);
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    if (len > KR_JSON_MAX_BYTES) return kr_fail_v1(ctx, 4, at);
    const unsigned char *src = hdr + 16;
    struct KrJsonBuf out = { NULL, 0, 0 };
    static const char hex[] = "0123456789abcdef";
    int ok = kr_jbuf_push(&out, '"');
    for (uint64_t i = 0; ok && i < len; i++) {
        unsigned char c = src[i];
        switch (c) {
            case '"': ok = kr_jbuf_append(&out, (const unsigned char *)"\\\"", 2); break;
            case '\\': ok = kr_jbuf_append(&out, (const unsigned char *)"\\\\", 2); break;
            case '\b': ok = kr_jbuf_append(&out, (const unsigned char *)"\\b", 2); break;
            case '\f': ok = kr_jbuf_append(&out, (const unsigned char *)"\\f", 2); break;
            case '\n': ok = kr_jbuf_append(&out, (const unsigned char *)"\\n", 2); break;
            case '\r': ok = kr_jbuf_append(&out, (const unsigned char *)"\\r", 2); break;
            case '\t': ok = kr_jbuf_append(&out, (const unsigned char *)"\\t", 2); break;
            default:
                if (c < 0x20u) {
                    unsigned char esc[6] = { '\\', 'u', '0', '0', (unsigned char)hex[c >> 4], (unsigned char)hex[c & 0xFu] };
                    ok = kr_jbuf_append(&out, esc, 6);
                } else {
                    ok = kr_jbuf_push(&out, c);
                }
                break;
        }
    }
    if (ok) ok = kr_jbuf_push(&out, '"');
    if (!ok) {
        free(out.data);
        return kr_fail_v1(ctx, 4, at);
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, (uint64_t)out.len, 1);
    if (st != 0) {
        free(out.data);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, out.data, out.len);
    free(out.data);
    return 0;
}

int32_t kr_json_minify_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                          int64_t *scalar_out, const unsigned char *hdr, uint64_t at) {
    if (!hdr || !scalar_out) return kr_fatal_v1(ctx);
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    if (len == 0 || len > KR_JSON_MAX_BYTES) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON input empty or exceeds 4 MiB", at);
    }
    struct KrJsonParser p = { hdr + 16, (size_t)len, 0, 0, NULL };
    struct KrJsonBuf out = { NULL, 0, 0 };
    if (!kr_json_parse_value(&p, &out)) {
        free(out.data);
        char msg[160];
        snprintf(msg, sizeof msg, "JSON error at byte %zu: %s", p.pos, p.err ? p.err : "invalid syntax");
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, msg, at);
    }
    kr_json_skip_ws(&p);
    if (p.pos != p.len) {
        free(out.data);
        char msg[128];
        snprintf(msg, sizeof msg, "JSON trailing characters at byte %zu", p.pos);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, msg, at);
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, (uint64_t)out.len, 1);
    if (st != 0) {
        free(out.data);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    if (out.len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, out.data, out.len);
    free(out.data);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_json_get_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                       int64_t *scalar_out, const unsigned char *doc_hdr,
                       const unsigned char *key_hdr, int64_t kind, uint64_t at) {
    if (!doc_hdr || !key_hdr || !scalar_out) return kr_fatal_v1(ctx);
    uint64_t dlen = 0, klen = 0;
    memcpy(&dlen, doc_hdr + 8, sizeof(uint64_t));
    memcpy(&klen, key_hdr + 8, sizeof(uint64_t));
    if (dlen == 0 || dlen > KR_JSON_MAX_BYTES) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON input empty or exceeds 4 MiB", at);
    }
    const unsigned char *kbytes = key_hdr + 16;
    struct KrJsonParser p = { doc_hdr + 16, (size_t)dlen, 0, 0, NULL };
    kr_json_skip_ws(&p);
    if (p.pos >= p.len || p.s[p.pos] != '{') {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON root must be an object", at);
    }
    p.pos++;
    kr_json_skip_ws(&p);
    if (p.pos < p.len && p.s[p.pos] == '}') {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 2, "JSON key not found", at);
    }

    int found = 0;
    int64_t found_i64 = 0;
    struct KrJsonBuf found_str = { NULL, 0, 0 };

    for (;;) {
        kr_json_skip_ws(&p);
        struct KrJsonBuf cur_key = { NULL, 0, 0 };
        if (!kr_json_parse_string(&p, NULL, &cur_key)) {
            free(cur_key.data);
            free(found_str.data);
            char msg[160];
            snprintf(msg, sizeof msg, "JSON error at byte %zu: %s", p.pos, p.err ? p.err : "invalid key");
            return kr_set_io_err(ctx, frame, slot, scalar_out, 4, msg, at);
        }
        int key_match = (cur_key.len == (size_t)klen)
            && (klen == 0 || memcmp(cur_key.data, kbytes, (size_t)klen) == 0);
        free(cur_key.data);

        kr_json_skip_ws(&p);
        if (p.pos >= p.len || p.s[p.pos] != ':') {
            free(found_str.data);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "expected ':' in JSON object", at);
        }
        p.pos++;
        kr_json_skip_ws(&p);

        if (key_match) {
            if (kind == 0) {
                free(found_str.data);
                found_str.data = NULL;
                found_str.len = 0;
                found_str.cap = 0;
                if (!kr_json_parse_string(&p, NULL, &found_str)) {
                    free(found_str.data);
                    return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON value is not a string", at);
                }
                found = 1;
            } else if (kind == 1) {
                size_t nstart = p.pos;
                if (!kr_json_parse_number(&p, NULL)) {
                    return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON value is not a number", at);
                }
                size_t nlen = p.pos - nstart;
                for (size_t i = 0; i < nlen; i++) {
                    unsigned char ch = p.s[nstart + i];
                    if (ch == '.' || ch == 'e' || ch == 'E') {
                        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON number is not an integer", at);
                    }
                }
                if (nlen == 0 || nlen >= 32) {
                    return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON integer out of i64 range", at);
                }
                char tmp[32];
                memcpy(tmp, p.s + nstart, nlen);
                tmp[nlen] = '\0';
                errno = 0;
                char *endp = NULL;
                long long parsed = strtoll(tmp, &endp, 10);
                if (errno == ERANGE || !endp || *endp != '\0') {
                    return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON integer out of i64 range", at);
                }
                found_i64 = (int64_t)parsed;
                found = 1;
            } else {
                if (p.pos + 4 <= p.len && memcmp(p.s + p.pos, "true", 4) == 0) {
                    p.pos += 4;
                    found_i64 = 1;
                    found = 1;
                } else if (p.pos + 5 <= p.len && memcmp(p.s + p.pos, "false", 5) == 0) {
                    p.pos += 5;
                    found_i64 = 0;
                    found = 1;
                } else {
                    return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON value is not a boolean", at);
                }
            }
        } else {
            if (!kr_json_parse_value(&p, NULL)) {
                free(found_str.data);
                char msg[160];
                snprintf(msg, sizeof msg, "JSON error at byte %zu: %s", p.pos, p.err ? p.err : "invalid value");
                return kr_set_io_err(ctx, frame, slot, scalar_out, 4, msg, at);
            }
        }

        kr_json_skip_ws(&p);
        if (p.pos < p.len && p.s[p.pos] == ',') {
            p.pos++;
            continue;
        }
        if (p.pos < p.len && p.s[p.pos] == '}') {
            p.pos++;
            break;
        }
        free(found_str.data);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "expected ',' or '}' in JSON object", at);
    }

    kr_json_skip_ws(&p);
    if (p.pos != p.len) {
        free(found_str.data);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "JSON trailing characters after object", at);
    }
    if (!found) {
        free(found_str.data);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 2, "JSON key not found", at);
    }
    if (kind == 0) {
        int32_t st = kr_alloc_v1(ctx, frame, slot, (uint64_t)found_str.len, 1);
        if (st != 0) {
            free(found_str.data);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        if (found_str.len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, found_str.data, found_str.len);
        free(found_str.data);
        scalar_out[0] = 0;
        scalar_out[1] = 0;
        return 0;
    }
    free(found_str.data);
    scalar_out[0] = 0;
    scalar_out[1] = found_i64;
    return 0;
}

// ============================================================================
// Closures — GC-traced lexical capture environment (2-ref container: [sbuf, mbuf])
// ============================================================================

int32_t kr_closure_env_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                          const uint64_t *scalar_src, uint64_t scalar_words,
                          const uint64_t *managed_src, uint64_t managed_words,
                          uint64_t at) {
    if (!ctx || !frame) return kr_fatal_v1(ctx);
    struct {
        struct Frame hdr;
        void *roots[3];
    } local;
    memset(local.roots, 0, sizeof local.roots);
    int32_t st = kr_enter_v1(ctx, &local.hdr, 3);
    if (st != 0) return kr_fatal_v1(ctx);

    // slot 0: 2-ref env header [0]=scalar_buf, [1]=managed_buf
    st = kr_alloc_refs_v1(ctx, &local.hdr, 0, 2);
    if (st != 0) {
        kr_leave_v1(ctx, &local.hdr);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    if (scalar_words > 0) {
        if (scalar_words > UINT64_MAX / 8) {
            kr_leave_v1(ctx, &local.hdr);
            return kr_fail_v1(ctx, 4, at);
        }
        st = kr_alloc_v1(ctx, &local.hdr, 1, scalar_words * 8, 8);
        if (st != 0) {
            kr_leave_v1(ctx, &local.hdr);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        memcpy((unsigned char *)local.roots[1] + 16, scalar_src, (size_t)(scalar_words * 8));
    }
    if (managed_words > 0) {
        st = kr_alloc_refs_v1(ctx, &local.hdr, 2, managed_words);
        if (st != 0) {
            kr_leave_v1(ctx, &local.hdr);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        memcpy((unsigned char *)local.roots[2] + 16, managed_src, (size_t)(managed_words * 8));
    }
    void **env_slots = (void **)((unsigned char *)local.roots[0] + 16);
    env_slots[0] = local.roots[1];
    env_slots[1] = local.roots[2];
    kr_frame_slots(frame)[slot] = local.roots[0];

    int32_t lv = kr_leave_v1(ctx, &local.hdr);
    return lv == 0 ? 0 : kr_fatal_v1(ctx);
}

int32_t kr_closure_load_v1(const void *env_ptr,
                           uint64_t *scalar_dst, uint64_t scalar_off, uint64_t scalar_words,
                           uint64_t *managed_dst, uint64_t managed_off, uint64_t managed_words) {
    if (!env_ptr) return 0;
    const void *const *env_slots = (const void *const *)((const unsigned char *)env_ptr + 16);
    if (scalar_words > 0 && env_slots[0] && scalar_dst) {
        const uint64_t *sbuf = (const uint64_t *)((const unsigned char *)env_slots[0] + 16);
        memcpy(scalar_dst, sbuf + scalar_off, (size_t)(scalar_words * 8));
    }
    if (managed_words > 0 && env_slots[1] && managed_dst) {
        const uint64_t *mbuf = (const uint64_t *)((const unsigned char *)env_slots[1] + 16);
        memcpy(managed_dst, mbuf + managed_off, (size_t)(managed_words * 8));
    }
    return 0;
}

// ============================================================================
// Native Bytes, std.encoding (Base64/Hex/URL), crypto bytes, binary fs I/O
// ============================================================================

int32_t kr_bytes_empty_v1(struct Context *ctx, struct Frame *frame, uint64_t slot, uint64_t at) {
    int32_t st = kr_alloc_v1(ctx, frame, slot, 0, 1);
    return st == 0 ? 0 : (st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx));
}

int32_t kr_bytes_clone_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                          const unsigned char *hdr, uint64_t at) {
    if (!hdr) return kr_fatal_v1(ctx);
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    int32_t st = kr_alloc_v1(ctx, frame, slot, len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    if (len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, hdr + 16, (size_t)len);
    return 0;
}

int32_t kr_bytes_len_v1(const unsigned char *hdr) {
    if (!hdr) return 0;
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    return (int32_t)len;
}

int32_t kr_bytes_at_v1(struct Context *ctx, const unsigned char *hdr, int64_t idx, int64_t *out) {
    if (!hdr || !out) return kr_fatal_v1(ctx);
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    if (idx < 0 || (uint64_t)idx >= len) {
        return kr_fail_msg_v1(ctx, (const unsigned char *)"Bytes index out of bounds", 25, 0);
    }
    *out = (int64_t)hdr[16 + (uint64_t)idx];
    return 0;
}

int32_t kr_bytes_get_opt_v1(const unsigned char *hdr, int64_t idx, int64_t *scalar_out) {
    if (!hdr || !scalar_out) return 0;
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    if (idx < 0 || (uint64_t)idx >= len) {
        scalar_out[0] = 0;
        scalar_out[1] = 0;
        return 0;
    }
    scalar_out[0] = 1;
    scalar_out[1] = (int64_t)hdr[16 + (uint64_t)idx];
    return 0;
}

int32_t kr_bytes_slice_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                          const unsigned char *hdr, int64_t start, int64_t end, uint64_t at) {
    if (!hdr) return kr_fatal_v1(ctx);
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    if (start < 0 || end < start || (uint64_t)end > len) {
        return kr_fail_msg_v1(ctx, (const unsigned char *)"Bytes slice out of bounds", 25, at);
    }
    uint64_t n = (uint64_t)(end - start);
    int32_t st = kr_alloc_v1(ctx, frame, slot, n, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    if (n > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, hdr + 16 + (uint64_t)start, (size_t)n);
    return 0;
}

int32_t kr_bytes_to_utf8_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                            int64_t *scalar_out, const unsigned char *hdr, uint64_t at) {
    if (!hdr || !scalar_out) return kr_fatal_v1(ctx);
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    if (len > 0 && !kr_valid_utf8(hdr + 16, len)) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid UTF-8 in Bytes", at);
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    if (len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, hdr + 16, (size_t)len);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_bytes_from_list_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                              int64_t *scalar_out, void *list_hdr, uint64_t at) {
    if (!list_hdr || !scalar_out) return kr_fatal_v1(ctx);
    int64_t n = kr_list_len_v1(list_hdr);
    if (n < 0 || (uint64_t)n > UINT64_C(16) * 1024 * 1024) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 5, "Bytes length out of range", at);
    }
    void **lslots = (void **)((unsigned char *)list_hdr + 16);
    const int64_t *sbuf = lslots[1] ? (const int64_t *)((unsigned char *)lslots[1] + 16) : NULL;
    for (int64_t i = 0; i < n; i++) {
        if (!sbuf || sbuf[i] < 0 || sbuf[i] > 255) {
            return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "byte value must be in 0..=255", at);
        }
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, (uint64_t)n, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    unsigned char *dst = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
    for (int64_t i = 0; i < n; i++) dst[i] = (unsigned char)sbuf[i];
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_bytes_to_list_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                            const unsigned char *hdr, uint64_t at) {
    if (!hdr) return kr_fatal_v1(ctx);
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    int32_t st = kr_list_new_v1(ctx, frame, slot, at);
    if (st != 0) return st;
    void *list = kr_frame_slots(frame)[slot];
    for (uint64_t i = 0; i < len; i++) {
        int64_t b = (int64_t)hdr[16 + i];
        st = kr_list_push_v1(ctx, list, 1, 0, &b, NULL, at);
        if (st != 0) return st;
    }
    return 0;
}

static int kr_b64_val(unsigned char c) {
    if (c >= 'A' && c <= 'Z') return (int)(c - 'A');
    if (c >= 'a' && c <= 'z') return 26 + (int)(c - 'a');
    if (c >= '0' && c <= '9') return 52 + (int)(c - '0');
    if (c == '+') return 62;
    if (c == '/') return 63;
    return -1;
}

int32_t kr_enc_encode_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                         const unsigned char *hdr, int64_t mode, uint64_t at) {
    if (!hdr) return kr_fatal_v1(ctx);
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    const unsigned char *src = hdr + 16;
    if (len > UINT64_C(8) * 1024 * 1024) return kr_fail_v1(ctx, 4, at);

    if (mode == 0) {
        // Base64 (RFC 4648)
        static const char b64[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        uint64_t out_len = ((len + 2) / 3) * 4;
        int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
        if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        unsigned char *dst = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
        uint64_t i = 0, o = 0;
        while (i + 3 <= len) {
            uint32_t v = ((uint32_t)src[i] << 16) | ((uint32_t)src[i + 1] << 8) | (uint32_t)src[i + 2];
            dst[o++] = (unsigned char)b64[(v >> 18) & 63];
            dst[o++] = (unsigned char)b64[(v >> 12) & 63];
            dst[o++] = (unsigned char)b64[(v >> 6) & 63];
            dst[o++] = (unsigned char)b64[v & 63];
            i += 3;
        }
        if (i < len) {
            uint32_t v = (uint32_t)src[i] << 16;
            if (i + 1 < len) v |= (uint32_t)src[i + 1] << 8;
            dst[o++] = (unsigned char)b64[(v >> 18) & 63];
            dst[o++] = (unsigned char)b64[(v >> 12) & 63];
            dst[o++] = (i + 1 < len) ? (unsigned char)b64[(v >> 6) & 63] : '=';
            dst[o++] = '=';
        }
        return 0;
    }
    if (mode == 1) {
        // Hex lowercase
        static const char hex[] = "0123456789abcdef";
        int32_t st = kr_alloc_v1(ctx, frame, slot, len * 2, 1);
        if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        unsigned char *dst = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
        for (uint64_t i = 0; i < len; i++) {
            dst[i * 2] = (unsigned char)hex[(src[i] >> 4) & 0xF];
            dst[i * 2 + 1] = (unsigned char)hex[src[i] & 0xF];
        }
        return 0;
    }
    // mode == 2: URL percent-encoding (RFC 3986 unreserved: A-Z a-z 0-9 - _ . ~)
    static const char HEX[] = "0123456789ABCDEF";
    uint64_t out_len = 0;
    for (uint64_t i = 0; i < len; i++) {
        unsigned char c = src[i];
        int unreserved = (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9')
            || c == '-' || c == '_' || c == '.' || c == '~';
        out_len += unreserved ? 1 : 3;
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
    if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    unsigned char *dst = (unsigned char *)kr_frame_slots(frame)[slot] + 16;
    uint64_t o = 0;
    for (uint64_t i = 0; i < len; i++) {
        unsigned char c = src[i];
        int unreserved = (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9')
            || c == '-' || c == '_' || c == '.' || c == '~';
        if (unreserved) {
            dst[o++] = c;
        } else {
            dst[o++] = '%';
            dst[o++] = (unsigned char)HEX[(c >> 4) & 0xF];
            dst[o++] = (unsigned char)HEX[c & 0xF];
        }
    }
    return 0;
}

int32_t kr_enc_decode_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                         int64_t *scalar_out, const unsigned char *hdr, int64_t mode, uint64_t at) {
    if (!hdr || !scalar_out) return kr_fatal_v1(ctx);
    uint64_t len = 0;
    memcpy(&len, hdr + 8, sizeof(uint64_t));
    const unsigned char *src = hdr + 16;
    if (len > UINT64_C(16) * 1024 * 1024) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 5, "encoded input exceeds 16 MiB", at);
    }

    if (mode == 0) {
        // Strict RFC 4648 Base64 decode
        if (len % 4 != 0) {
            return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid base64 length", at);
        }
        if (len == 0) {
            int32_t st = kr_alloc_v1(ctx, frame, slot, 0, 1);
            if (st != 0) return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
            scalar_out[0] = 0;
            scalar_out[1] = 0;
            return 0;
        }
        uint64_t pad = 0;
        if (src[len - 1] == '=') pad++;
        if (src[len - 2] == '=') pad++;
        uint64_t out_len = (len / 4) * 3 - pad;
        unsigned char *tmp = (unsigned char *)malloc((size_t)(out_len > 0 ? out_len : 1));
        if (!tmp) return kr_fail_v1(ctx, 4, at);
        uint64_t o = 0;
        for (uint64_t i = 0; i < len; i += 4) {
            int last = (i + 4 == len);
            int a = kr_b64_val(src[i]);
            int b = kr_b64_val(src[i + 1]);
            int c = (last && pad == 2 && src[i + 2] == '=') ? 0 : kr_b64_val(src[i + 2]);
            int d = (last && pad >= 1 && src[i + 3] == '=') ? 0 : kr_b64_val(src[i + 3]);
            if (a < 0 || b < 0 || c < 0 || d < 0) {
                free(tmp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid base64 character", at);
            }
            if (last && pad == 2 && (b & 0x0F) != 0) {
                free(tmp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "non-zero base64 trailing bits", at);
            }
            if (last && pad == 1 && (c & 0x03) != 0) {
                free(tmp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "non-zero base64 trailing bits", at);
            }
            uint32_t v = ((uint32_t)a << 18) | ((uint32_t)b << 12) | ((uint32_t)c << 6) | (uint32_t)d;
            tmp[o++] = (unsigned char)((v >> 16) & 0xFF);
            if (!last || pad < 2) tmp[o++] = (unsigned char)((v >> 8) & 0xFF);
            if (!last || pad == 0) tmp[o++] = (unsigned char)(v & 0xFF);
        }
        int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
        if (st != 0) {
            free(tmp);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        if (out_len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, tmp, (size_t)out_len);
        free(tmp);
        scalar_out[0] = 0;
        scalar_out[1] = 0;
        return 0;
    }
    if (mode == 1) {
        // Strict hex decode
        if (len % 2 != 0) {
            return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid hex length (must be even)", at);
        }
        uint64_t out_len = len / 2;
        unsigned char *tmp = (unsigned char *)malloc((size_t)(out_len > 0 ? out_len : 1));
        if (!tmp) return kr_fail_v1(ctx, 4, at);
        for (uint64_t i = 0; i < out_len; i++) {
            int hi = kr_hex_val(src[i * 2]);
            int lo = kr_hex_val(src[i * 2 + 1]);
            if (hi < 0 || lo < 0) {
                free(tmp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid hex digit", at);
            }
            tmp[i] = (unsigned char)((hi << 4) | lo);
        }
        int32_t st = kr_alloc_v1(ctx, frame, slot, out_len, 1);
        if (st != 0) {
            free(tmp);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        if (out_len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, tmp, (size_t)out_len);
        free(tmp);
        scalar_out[0] = 0;
        scalar_out[1] = 0;
        return 0;
    }
    // mode == 2: Strict URL percent-decoding with UTF-8 validation
    unsigned char *tmp = (unsigned char *)malloc((size_t)(len > 0 ? len : 1));
    if (!tmp) return kr_fail_v1(ctx, 4, at);
    uint64_t o = 0;
    for (uint64_t i = 0; i < len; i++) {
        if (src[i] == '%') {
            if (i + 2 >= len) {
                free(tmp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "truncated percent-encoding", at);
            }
            int hi = kr_hex_val(src[i + 1]);
            int lo = kr_hex_val(src[i + 2]);
            if (hi < 0 || lo < 0) {
                free(tmp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "invalid percent-encoding hex", at);
            }
            tmp[o++] = (unsigned char)((hi << 4) | lo);
            i += 2;
        } else {
            tmp[o++] = src[i];
        }
    }
    if (o > 0 && !kr_valid_utf8(tmp, o)) {
        free(tmp);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 4, "URL-decoded bytes are not valid UTF-8", at);
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, o, 1);
    if (st != 0) {
        free(tmp);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    if (o > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, tmp, (size_t)o);
    free(tmp);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_crypto_bytes_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                           int64_t *scalar_out, int64_t n, uint64_t at) {
    if (!scalar_out) return kr_fatal_v1(ctx);
    if (n < 0 || n > 65536) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "crypto random byte count must be 0..=65536", at);
    }
    unsigned char *tmp = (unsigned char *)malloc((size_t)(n > 0 ? n : 1));
    if (!tmp) return kr_fail_v1(ctx, 4, at);
    size_t filled = 0;
    while (filled < (size_t)n) {
        ssize_t got = getrandom(tmp + filled, (size_t)n - filled, 0);
        if (got < 0) {
            if (errno == EINTR) continue;
            free(tmp);
            return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "OS getrandom failed", at);
        }
        filled += (size_t)got;
    }
    int32_t st = kr_alloc_v1(ctx, frame, slot, (uint64_t)n, 1);
    if (st != 0) {
        free(tmp);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    if (n > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, tmp, (size_t)n);
    free(tmp);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_fs_read_bytes_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                            int64_t *scalar_out, const unsigned char *phdr, uint64_t at) {
    if (!phdr || !scalar_out) return kr_fatal_v1(ctx);
    char *cpath = kr_cstr_path(phdr);
    if (!cpath) return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid file path", at);
    FILE *fp = fopen(cpath, "rb");
    free(cpath);
    if (!fp) return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "cannot open file for reading", at);

    const size_t max_bytes = (size_t)16 * 1024 * 1024;
    size_t cap = 4096, len = 0;
    unsigned char *buf = (unsigned char *)malloc(cap);
    if (!buf) { fclose(fp); return kr_fail_v1(ctx, 4, at); }
    for (;;) {
        if (len == cap) {
            if (cap >= max_bytes) {
                free(buf);
                fclose(fp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 5, "binary file exceeds 16 MiB", at);
            }
            size_t next = cap * 2;
            if (next > max_bytes) next = max_bytes;
            unsigned char *nb = (unsigned char *)realloc(buf, next);
            if (!nb) { free(buf); fclose(fp); return kr_fail_v1(ctx, 4, at); }
            buf = nb;
            cap = next;
        }
        size_t got = fread(buf + len, 1, cap - len, fp);
        len += got;
        if (got == 0) {
            if (ferror(fp)) {
                free(buf);
                fclose(fp);
                return kr_set_io_err(ctx, frame, slot, scalar_out, 3, "file read error", at);
            }
            break;
        }
    }
    fclose(fp);
    int32_t st = kr_alloc_v1(ctx, frame, slot, (uint64_t)len, 1);
    if (st != 0) {
        free(buf);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    if (len > 0) memcpy((unsigned char *)kr_frame_slots(frame)[slot] + 16, buf, len);
    free(buf);
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

int32_t kr_fs_write_bytes_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                             int64_t *scalar_out, const unsigned char *phdr,
                             const unsigned char *bhdr, uint64_t at) {
    if (!phdr || !bhdr || !scalar_out) return kr_fatal_v1(ctx);
    char *cpath = kr_cstr_path(phdr);
    if (!cpath) return kr_set_io_err(ctx, frame, slot, scalar_out, 6, "invalid file path", at);
    FILE *fp = fopen(cpath, "wb");
    free(cpath);
    if (!fp) return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "cannot open file for writing", at);
    uint64_t len = 0;
    memcpy(&len, bhdr + 8, sizeof(uint64_t));
    if (len > 0 && fwrite(bhdr + 16, 1, (size_t)len, fp) != (size_t)len) {
        fclose(fp);
        return kr_set_io_err(ctx, frame, slot, scalar_out, 1, "binary file write failed", at);
    }
    if (fclose(fp) != 0) {
        return kr_set_io_err(ctx, frame, slot, scalar_out, 2, "binary file close failed", at);
    }
    scalar_out[0] = 0;
    scalar_out[1] = 0;
    return 0;
}

/* ======================== Stackless Async/Await Runtime (v1) ======================== */
/*
 * GC-traced Task<T> layout: kr_alloc_refs_v1(6):
 *   ref[0]: meta raw buffer (64 bytes = 8 x uint64_t):
 *             [0] state: 0 = init, 1..N = suspended at await k,
 *                        KR_TASK_STATE_DONE = completed, KR_TASK_STATE_CANCELLED = cancelled
 *             [1] poll_fn: int32_t (*)(Context*, void* task_ptr, int64_t* out_status)
 *             [2] due_ms: monotonic ms deadline for timer tasks
 *             [3] res_s: scalar word count of T
 *             [4] res_m: managed word count of T
 *             [5] kind: 0 = state-machine, 1 = timer (sleep), 2 = yield_now
 *             [6] last scheduler turn polled (including polls through await)
 *             [7] last turn visited during wakeup discovery
 *   ref[1]: frame_scalars raw buffer (frame_s * 8 bytes) or NULL
 *   ref[2]: frame_managed ref array (frame_m refs) or NULL  (GC-traced!)
 *   ref[3]: res_scalars raw buffer (res_s * 8 bytes) or NULL
 *   ref[4]: res_managed ref array (res_m refs) or NULL      (GC-traced!)
 *   ref[5]: awaited_child Task pointer or NULL              (GC-traced!)
 *
 * All task allocations and scheduler ticks execute strictly on Kurumi's GC main thread.
 */

#define KR_TASK_STATE_DONE      UINT64_C(0xFFFFFFFFFFFFFFFE)
#define KR_TASK_STATE_CANCELLED UINT64_C(0xFFFFFFFFFFFFFFFF)
#define KR_TASK_SCHED_MAX       65536u
#define KR_TASK_META_BYTES      (8 * sizeof(uint64_t))

typedef int32_t (*kr_task_poll_fn)(struct Context *, void *, int64_t *);

static struct Frame *kr_active_sched_frame = NULL;
static uint64_t kr_active_sched_cap = 0;
static uint64_t kr_active_sched_len = 0;
/* All slots below this cursor are occupied. Only store indices across GC. */
static uint64_t kr_active_sched_cursor = 0;

static void kr_task_clear_active(void **items, uint64_t index) {
    items[index] = NULL;
    if (index < kr_active_sched_cursor) kr_active_sched_cursor = index;
}
static uint64_t kr_next_turn = 0;
static uint64_t kr_active_turn = 0;

static uint64_t kr_task_now_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0;
    return (uint64_t)ts.tv_sec * UINT64_C(1000) + (uint64_t)(ts.tv_nsec / 1000000L);
}

static inline uint64_t *kr_task_meta(void *task_ptr) {
    void **refs = (void **)((unsigned char *)task_ptr + 16);
    return (uint64_t *)((unsigned char *)refs[0] + 16);
}

static inline void **kr_task_refs(void *task_ptr) {
    return (void **)((unsigned char *)task_ptr + 16);
}

/* GC headers hold the actual payload size in bytes. Validate both lanes
   before copying either, including offsets that would wrap on addition. */
static int kr_task_range(void *buffer, uint64_t off, uint64_t count, const void *other) {
    if (!count) return 1;
    if (!buffer || !other) return 0;
    uint64_t bytes;
    memcpy(&bytes, (unsigned char *)buffer + 8, sizeof bytes);
    uint64_t words = bytes / 8;
    return off <= words && count <= words - off;
}

/* Leaf helpers cannot detach a context. Report a controlled failure so
   generated callers unwind their root frames normally. */
static int32_t kr_task_invalid_frame(void) {
    static const unsigned char msg[] = "invalid async task frame or result";
    return kr_fail_msg_v1(NULL, msg, sizeof msg - 1, 0);
}

static int32_t kr_task_register_active(struct Context *ctx, void *task_ptr, uint64_t at) {
    if (!kr_active_sched_frame || !task_ptr) return 0;
    /* Keep task_ptr rooted in a local frame in case growing the scheduler list triggers GC. */
    struct { struct Frame hdr; void *roots[2]; } f;
    memset(f.roots, 0, sizeof f.roots);
    if (kr_enter_v1(ctx, &f.hdr, 2) != 0) return kr_fatal_v1(ctx);
    void **fslots = kr_frame_slots(&f.hdr);
    fslots[0] = task_ptr;
    void **sched_slots = kr_frame_slots(kr_active_sched_frame);
    void *arr = sched_slots[1];

    /* Preserve first-free registration order without repeatedly walking the
       entire occupied prefix when many tasks are spawned in a single turn. */
    if (arr) {
        void **items = kr_obj_ptrs(arr);
        while (kr_active_sched_cursor < kr_active_sched_len && items[kr_active_sched_cursor]) {
            kr_active_sched_cursor++;
        }
        if (kr_active_sched_cursor < kr_active_sched_len) {
            items[kr_active_sched_cursor++] = fslots[0];
            int32_t cl = kr_leave_v1(ctx, &f.hdr);
            return cl == 0 ? 0 : kr_fatal_v1(ctx);
        }
    }

    if (kr_active_sched_len >= kr_active_sched_cap) {
        uint64_t next_cap = kr_active_sched_cap == 0 ? 32 : kr_active_sched_cap * 2;
        if (next_cap > KR_TASK_SCHED_MAX) {
            (void)kr_leave_v1(ctx, &f.hdr);
            static const unsigned char lim_msg[] = "async scheduler active task limit exceeded";
            return kr_fail_msg_v1(ctx, lim_msg, sizeof(lim_msg) - 1, at);
        }
        int32_t st = kr_alloc_refs_v1(ctx, &f.hdr, 1, next_cap);
        if (st != 0) {
            (void)kr_leave_v1(ctx, &f.hdr);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        void *new_arr = fslots[1];
        void **dst = (void **)((unsigned char *)new_arr + 16);
        void *old_arr = sched_slots[1];
        if (old_arr && kr_active_sched_len > 0) {
            void **src = (void **)((unsigned char *)old_arr + 16);
            memcpy(dst, src, (size_t)(kr_active_sched_len * sizeof(void *)));
        }
        sched_slots[1] = new_arr;
        kr_active_sched_cap = next_cap;
    }

    void **items = (void **)((unsigned char *)sched_slots[1] + 16);
    items[kr_active_sched_len++] = fslots[0];
    kr_active_sched_cursor = kr_active_sched_len;
    int32_t cl = kr_leave_v1(ctx, &f.hdr);
    return cl == 0 ? 0 : kr_fatal_v1(ctx);
}

int32_t kr_task_new_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                       uint64_t poll_fn_ptr, const uint64_t *cfg,
                       const uint64_t *init_s, void *const *init_m) {
    if (!cfg || !frame || slot >= frame->count || !poll_fn_ptr) return kr_task_invalid_frame();
    uint64_t frame_s = cfg[0];
    uint64_t frame_m = cfg[1];
    uint64_t res_s = cfg[2];
    uint64_t res_m = cfg[3];
    uint64_t init_s_cnt = cfg[4];
    uint64_t init_m_cnt = cfg[5];
    uint64_t at = cfg[6];
    if (init_s_cnt > frame_s || init_m_cnt > frame_m ||
        (init_s_cnt && !init_s) || (init_m_cnt && !init_m) ||
        frame_s > SIZE_MAX / 8 || frame_m > SIZE_MAX / 8 ||
        res_s > SIZE_MAX / 8 || res_m > SIZE_MAX / 8) return kr_task_invalid_frame();

    struct { struct Frame hdr; void *roots[7]; } lf;
    memset(lf.roots, 0, sizeof lf.roots);
    /* lf slots: 0=task, 1=meta, 2=frame_s, 3=frame_m, 4=res_s, 5=res_m, 6=init_m_copy */
    if (kr_enter_v1(ctx, &lf.hdr, 7) != 0) return kr_fatal_v1(ctx);
    void **ls = kr_frame_slots(&lf.hdr);

    /* Root init_m pointers immediately before any further allocations can trigger GC. */
    if (init_m_cnt > 0 && init_m) {
        int32_t st = kr_alloc_refs_v1(ctx, &lf.hdr, 6, init_m_cnt);
        if (st != 0) {
            (void)kr_leave_v1(ctx, &lf.hdr);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        memcpy((unsigned char *)ls[6] + 16, init_m, (size_t)(init_m_cnt * sizeof(void *)));
    }

    int32_t st = kr_alloc_refs_v1(ctx, &lf.hdr, 0, 6);
    if (st != 0) {
        (void)kr_leave_v1(ctx, &lf.hdr);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    st = kr_alloc_v1(ctx, &lf.hdr, 1, KR_TASK_META_BYTES, 1);
    if (st != 0) {
        (void)kr_leave_v1(ctx, &lf.hdr);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    uint64_t *meta = (uint64_t *)((unsigned char *)ls[1] + 16);
    meta[0] = 0;
    meta[1] = poll_fn_ptr;
    meta[2] = 0;
    meta[3] = res_s;
    meta[4] = res_m;
    meta[5] = 0; /* kind = state-machine */
    meta[6] = meta[7] = 0;

    if (frame_s > 0) {
        st = kr_alloc_v1(ctx, &lf.hdr, 2, frame_s * 8, 1);
        if (st != 0) {
            (void)kr_leave_v1(ctx, &lf.hdr);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        if (init_s_cnt > 0 && init_s) {
            memcpy((unsigned char *)ls[2] + 16, init_s, (size_t)(init_s_cnt * sizeof(uint64_t)));
        }
    }
    if (frame_m > 0) {
        st = kr_alloc_refs_v1(ctx, &lf.hdr, 3, frame_m);
        if (st != 0) {
            (void)kr_leave_v1(ctx, &lf.hdr);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
        if (init_m_cnt > 0 && ls[6]) {
            memcpy((unsigned char *)ls[3] + 16, (unsigned char *)ls[6] + 16,
                   (size_t)(init_m_cnt * sizeof(void *)));
        }
    }
    if (res_s > 0) {
        st = kr_alloc_v1(ctx, &lf.hdr, 4, res_s * 8, 1);
        if (st != 0) {
            (void)kr_leave_v1(ctx, &lf.hdr);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
    }
    if (res_m > 0) {
        st = kr_alloc_refs_v1(ctx, &lf.hdr, 5, res_m);
        if (st != 0) {
            (void)kr_leave_v1(ctx, &lf.hdr);
            return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
        }
    }

    void **trefs = kr_task_refs(ls[0]);
    trefs[0] = ls[1];
    trefs[1] = ls[2];
    trefs[2] = ls[3];
    trefs[3] = ls[4];
    trefs[4] = ls[5];
    trefs[5] = NULL;

    kr_frame_slots(frame)[slot] = ls[0];
    st = kr_task_register_active(ctx, ls[0], at);
    int32_t cl = kr_leave_v1(ctx, &lf.hdr);
    if (st != 0) return st;
    return cl == 0 ? 0 : kr_fatal_v1(ctx);
}

int32_t kr_task_sleep_v1(struct Context *ctx, struct Frame *frame, uint64_t slot,
                         int64_t delay_ms, uint64_t at) {
    if (!frame || slot >= frame->count) return kr_task_invalid_frame();
    struct { struct Frame hdr; void *roots[2]; } lf;
    memset(lf.roots, 0, sizeof lf.roots);
    if (kr_enter_v1(ctx, &lf.hdr, 2) != 0) return kr_fatal_v1(ctx);
    void **ls = kr_frame_slots(&lf.hdr);
    int32_t st = kr_alloc_refs_v1(ctx, &lf.hdr, 0, 6);
    if (st != 0) {
        (void)kr_leave_v1(ctx, &lf.hdr);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    st = kr_alloc_v1(ctx, &lf.hdr, 1, KR_TASK_META_BYTES, 1);
    if (st != 0) {
        (void)kr_leave_v1(ctx, &lf.hdr);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    uint64_t now = kr_task_now_ms();
    uint64_t add = delay_ms > 0 ? (uint64_t)delay_ms : 0;
    uint64_t *meta = (uint64_t *)((unsigned char *)ls[1] + 16);
    meta[0] = 0;
    meta[1] = 0;
    meta[2] = now + add;
    meta[3] = 0;
    meta[4] = 0;
    meta[5] = 1; /* kind = timer */
    meta[6] = meta[7] = 0;

    void **trefs = kr_task_refs(ls[0]);
    trefs[0] = ls[1];
    trefs[1] = NULL;
    trefs[2] = NULL;
    trefs[3] = NULL;
    trefs[4] = NULL;
    trefs[5] = NULL;

    kr_frame_slots(frame)[slot] = ls[0];
    st = kr_task_register_active(ctx, ls[0], at);
    int32_t cl = kr_leave_v1(ctx, &lf.hdr);
    if (st != 0) return st;
    return cl == 0 ? 0 : kr_fatal_v1(ctx);
}

int32_t kr_task_yield_v1(struct Context *ctx, struct Frame *frame, uint64_t slot, uint64_t at) {
    if (!frame || slot >= frame->count) return kr_task_invalid_frame();
    struct { struct Frame hdr; void *roots[2]; } lf;
    memset(lf.roots, 0, sizeof lf.roots);
    if (kr_enter_v1(ctx, &lf.hdr, 2) != 0) return kr_fatal_v1(ctx);
    void **ls = kr_frame_slots(&lf.hdr);
    int32_t st = kr_alloc_refs_v1(ctx, &lf.hdr, 0, 6);
    if (st != 0) {
        (void)kr_leave_v1(ctx, &lf.hdr);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    st = kr_alloc_v1(ctx, &lf.hdr, 1, KR_TASK_META_BYTES, 1);
    if (st != 0) {
        (void)kr_leave_v1(ctx, &lf.hdr);
        return st == 70 ? kr_fail_v1(ctx, 4, at) : kr_fatal_v1(ctx);
    }
    uint64_t *meta = (uint64_t *)((unsigned char *)ls[1] + 16);
    meta[0] = 0;
    meta[1] = 0;
    meta[2] = 0;
    meta[3] = 0;
    meta[4] = 0;
    meta[5] = 2; /* kind = yield_now */
    meta[6] = meta[7] = 0;

    void **trefs = kr_task_refs(ls[0]);
    trefs[0] = ls[1];
    trefs[1] = NULL;
    trefs[2] = NULL;
    trefs[3] = NULL;
    trefs[4] = NULL;
    trefs[5] = NULL;

    kr_frame_slots(frame)[slot] = ls[0];
    st = kr_task_register_active(ctx, ls[0], at);
    int32_t cl = kr_leave_v1(ctx, &lf.hdr);
    if (st != 0) return st;
    return cl == 0 ? 0 : kr_fatal_v1(ctx);
}

int64_t kr_task_state_v1(void *task_ptr) {
    if (!task_ptr) return -1;
    uint64_t st = kr_task_meta(task_ptr)[0];
    if (st == KR_TASK_STATE_DONE) return -2;
    if (st == KR_TASK_STATE_CANCELLED) return -1;
    return (int64_t)st;
}

int32_t kr_task_save_frame_v1(void *task_ptr, uint64_t state, void *child_ptr,
                              const uint64_t *s_src, uint64_t s_cnt,
                              void *const *m_src, uint64_t m_cnt) {
    if (!task_ptr) return kr_task_invalid_frame();
    uint64_t *meta = kr_task_meta(task_ptr);
    void **trefs = kr_task_refs(task_ptr);
    if (!state || state >= KR_TASK_STATE_DONE || !child_ptr ||
        meta[0] >= KR_TASK_STATE_DONE ||
        !kr_task_range(trefs[1], 0, s_cnt, s_src) ||
        !kr_task_range(trefs[2], 0, m_cnt, m_src)) return kr_task_invalid_frame();
    meta[0] = state;
    trefs[5] = child_ptr;
    if (s_cnt > 0) {
        memcpy((unsigned char *)trefs[1] + 16, s_src, (size_t)(s_cnt * sizeof(uint64_t)));
    }
    if (m_cnt > 0) {
        memcpy((unsigned char *)trefs[2] + 16, m_src, (size_t)(m_cnt * sizeof(void *)));
    }
    return 0;
}

int32_t kr_task_load_local_v1(void *task_ptr, uint64_t *s_dst, uint64_t s_off, uint64_t s_cnt,
                              void **m_dst, uint64_t m_off, uint64_t m_cnt) {
    if (!task_ptr) return kr_task_invalid_frame();
    void **trefs = kr_task_refs(task_ptr);
    if (kr_task_meta(task_ptr)[0] >= KR_TASK_STATE_DONE ||
        !kr_task_range(trefs[1], s_off, s_cnt, s_dst) ||
        !kr_task_range(trefs[2], m_off, m_cnt, m_dst)) return kr_task_invalid_frame();
    if (s_cnt > 0) {
        const uint64_t *src = (const uint64_t *)((unsigned char *)trefs[1] + 16);
        memcpy(s_dst, src + s_off, (size_t)(s_cnt * sizeof(uint64_t)));
    }
    if (m_cnt > 0) {
        void *const *src = (void *const *)((unsigned char *)trefs[2] + 16);
        memcpy(m_dst, src + m_off, (size_t)(m_cnt * sizeof(void *)));
    }
    return 0;
}

void *kr_task_child_v1(void *task_ptr) {
    if (!task_ptr) return NULL;
    return kr_task_refs(task_ptr)[5];
}

int32_t kr_task_poll_v1(struct Context *ctx, void *task_ptr, int64_t *out_status) {
    if (!task_ptr || !out_status) return kr_fatal_v1(ctx);
    uint64_t *meta = kr_task_meta(task_ptr);
    uint64_t st = meta[0];
    if (st == KR_TASK_STATE_DONE) {
        *out_status = 1;
        return 0;
    }
    if (st == KR_TASK_STATE_CANCELLED) {
        *out_status = 2;
        return 0;
    }
    /* An await can reach the same task as the active list, or another
       waiter, in this turn. Terminal results above stay immediately visible. */
    if (kr_active_turn) {
        if (meta[6] == kr_active_turn) {
            *out_status = 0;
            return 0;
        }
        meta[6] = kr_active_turn;
    }
    uint64_t kind = meta[5];
    if (kind == 1) {
        /* Timer task */
        if (kr_task_now_ms() >= meta[2]) {
            meta[0] = KR_TASK_STATE_DONE;
            *out_status = 1;
        } else {
            *out_status = 0;
        }
        return 0;
    }
    if (kind == 2) {
        /* Yield task: suspends once, then completes on next poll */
        if (st == 0) {
            meta[0] = 1;
            *out_status = 0;
        } else {
            meta[0] = KR_TASK_STATE_DONE;
            *out_status = 1;
        }
        return 0;
    }
    kr_task_poll_fn fn = (kr_task_poll_fn)(uintptr_t)meta[1];
    if (!fn) return kr_fatal_v1(ctx);
    return fn(ctx, task_ptr, out_status);
}

int32_t kr_task_take_result_v1(void *child_ptr, uint64_t *s_dst, uint64_t s_cnt,
                               void **m_dst, uint64_t m_cnt) {
    if (!child_ptr) return kr_task_invalid_frame();
    void **trefs = kr_task_refs(child_ptr);
    uint64_t *meta = kr_task_meta(child_ptr);
    if (meta[0] != KR_TASK_STATE_DONE || s_cnt != meta[3] || m_cnt != meta[4] ||
        !kr_task_range(trefs[3], 0, s_cnt, s_dst) ||
        !kr_task_range(trefs[4], 0, m_cnt, m_dst)) return kr_task_invalid_frame();
    if (s_cnt > 0) {
        memcpy(s_dst, (unsigned char *)trefs[3] + 16, (size_t)(s_cnt * sizeof(uint64_t)));
    }
    if (m_cnt > 0) {
        memcpy(m_dst, (unsigned char *)trefs[4] + 16, (size_t)(m_cnt * sizeof(void *)));
    }
    return 0;
}

int32_t kr_task_complete_v1(void *task_ptr, const uint64_t *s_src, uint64_t s_cnt,
                            void *const *m_src, uint64_t m_cnt) {
    if (!task_ptr) return kr_task_invalid_frame();
    uint64_t *meta = kr_task_meta(task_ptr);
    void **trefs = kr_task_refs(task_ptr);
    if (meta[0] >= KR_TASK_STATE_DONE || s_cnt != meta[3] || m_cnt != meta[4] ||
        !kr_task_range(trefs[3], 0, s_cnt, s_src) ||
        !kr_task_range(trefs[4], 0, m_cnt, m_src)) return kr_task_invalid_frame();
    if (s_cnt > 0) {
        memcpy((unsigned char *)trefs[3] + 16, s_src, (size_t)(s_cnt * sizeof(uint64_t)));
    }
    if (m_cnt > 0) {
        memcpy((unsigned char *)trefs[4] + 16, m_src, (size_t)(m_cnt * sizeof(void *)));
    }
    meta[0] = KR_TASK_STATE_DONE;
    /* Release suspended frame & child references immediately for GC reclamation. */
    trefs[1] = NULL;
    trefs[2] = NULL;
    trefs[5] = NULL;
    return 0;
}

int64_t kr_task_cancel_v1(void *task_ptr) {
    if (!task_ptr) return 0;
    uint64_t *meta = kr_task_meta(task_ptr);
    if (meta[0] == KR_TASK_STATE_DONE || meta[0] == KR_TASK_STATE_CANCELLED) {
        return 0;
    }
    /* Cancel the awaited-child chain as well so cancelled work cannot keep
       producing side effects through tasks still registered in the scheduler. */
    void *cur = task_ptr;
    /* Marking before following the child also terminates cycles. */
    while (cur) {
        uint64_t *cm = kr_task_meta(cur);
        if (cm[0] == KR_TASK_STATE_DONE || cm[0] == KR_TASK_STATE_CANCELLED) break;
        cm[0] = KR_TASK_STATE_CANCELLED;
        void **crefs = kr_task_refs(cur);
        void *child = crefs[5];
        crefs[1] = NULL;
        crefs[2] = NULL;
        crefs[3] = NULL;
        crefs[4] = NULL;
        crefs[5] = NULL;
        cur = child;
    }
    return 1;
}

int64_t kr_task_is_done_v1(void *task_ptr) {
    if (!task_ptr) return 1;
    uint64_t st = kr_task_meta(task_ptr)[0];
    return (st == KR_TASK_STATE_DONE || st == KR_TASK_STATE_CANCELLED) ? 1 : 0;
}

static void kr_task_find_min_due(void *task_ptr, int *has_due, uint64_t *min_due, int *runnable) {
    while (task_ptr) {
        uint64_t *meta = kr_task_meta(task_ptr);
        /* A child may have been cancelled after its waiter ran, or a
           newly registered task may have missed this turn's scan. */
        if (meta[0] >= KR_TASK_STATE_DONE || meta[6] != kr_active_turn) {
            *runnable = 1;
            return;
        }
        if (meta[7] == kr_active_turn) return;
        meta[7] = kr_active_turn;
        if (meta[5] == 1) {
            if (!*has_due || meta[2] < *min_due) {
                *has_due = 1;
                *min_due = meta[2];
            }
            return;
        }
        if (meta[5] == 2) {
            *runnable = 1;
            return;
        }
        task_ptr = kr_task_refs(task_ptr)[5];
    }
}

int32_t kr_task_block_on_v1(struct Context *ctx, void *root_task) {
    struct { struct Frame hdr; void *roots[2]; } sched_frame;
    memset(sched_frame.roots, 0, sizeof sched_frame.roots);
    if (kr_enter_v1(ctx, &sched_frame.hdr, 2) != 0) return kr_fatal_v1(ctx);
    void **sslots = kr_frame_slots(&sched_frame.hdr);
    sslots[0] = root_task;
    sslots[1] = NULL;

    struct Frame *prev_frame = kr_active_sched_frame;
    uint64_t prev_cap = kr_active_sched_cap;
    uint64_t prev_len = kr_active_sched_len;
    uint64_t prev_cursor = kr_active_sched_cursor;
    uint64_t prev_turn = kr_active_turn;
    kr_active_sched_frame = &sched_frame.hdr;
    kr_active_sched_cap = 0;
    kr_active_sched_len = 0;
    kr_active_sched_cursor = 0;

    int32_t final_status = 0;
    for (;;) {
        kr_active_turn = ++kr_next_turn;
        int progressed = 0;
        int64_t root_st = 0;
        int32_t rc = kr_task_poll_v1(ctx, sslots[0], &root_st);
        if (rc != 0) {
            final_status = rc;
            break;
        }
        if (root_st != 0) {
            final_status = 0;
            break;
        }

        /* Poll all concurrently spawned active tasks on this main thread. */
        uint64_t scan_len = kr_active_sched_len;
        for (uint64_t i = 0; i < scan_len; i++) {
            void *arr = sslots[1];
            if (!arr) break;
            void **items = (void **)((unsigned char *)arr + 16);
            void *t = items[i];
            if (!t || t == sslots[0]) continue;
            uint64_t *tm = kr_task_meta(t);
            if (tm[0] == KR_TASK_STATE_DONE || tm[0] == KR_TASK_STATE_CANCELLED) {
                kr_task_clear_active(items, i);
                continue;
            }
            int64_t tst = 0;
            rc = kr_task_poll_v1(ctx, t, &tst);
            if (rc != 0) {
                final_status = rc;
                goto done;
            }
            if (tst != 0) {
                /* Re-fetch arr in case polling grew the active list. */
                arr = sslots[1];
                if (arr) {
                    kr_task_clear_active(kr_obj_ptrs(arr), i);
                }
                progressed = 1;
            }
        }

        /* If any task finished, immediately re-poll root_task without sleeping. */
        if (progressed) continue;

        /* Find nearest monotonic timer deadline across root_task and active tasks (zero busy-spin). */
        int has_due = 0;
        int runnable = 0;
        uint64_t min_due = 0;
        kr_task_find_min_due(sslots[0], &has_due, &min_due, &runnable);
        if (sslots[1]) {
            void **items = (void **)((unsigned char *)sslots[1] + 16);
            for (uint64_t i = 0; i < kr_active_sched_len; i++) {
                if (items[i]) {
                    kr_task_find_min_due(items[i], &has_due, &min_due, &runnable);
                }
            }
        }
        if (runnable) continue;
        if (has_due) {
            uint64_t now = kr_task_now_ms();
            if (min_due > now) {
                uint64_t wait_ms = min_due - now;
                struct timespec req;
                req.tv_sec = (time_t)(wait_ms / 1000);
                req.tv_nsec = (long)((wait_ms % 1000) * 1000000u);
                (void)nanosleep(&req, NULL);
            }
            continue;
        }
        /* No timers or yields pending while root is still pending -> deadlock guard. */
        static const unsigned char dl_msg[] = "async scheduler deadlock: no pending wakeup";
        final_status = kr_fail_msg_v1(ctx, dl_msg, sizeof(dl_msg) - 1, 0);
        break;
    }

done:
    /* The root owns this scheduler scope. Cancel outstanding work while its
       roots are still valid. A fatal return already detached the GC context. */
    if (final_status != 71) {
        kr_task_cancel_v1(sslots[0]);
        if (sslots[1]) {
            void **items = kr_obj_ptrs(sslots[1]);
            for (uint64_t i = 0; i < kr_active_sched_len; i++) {
                kr_task_cancel_v1(items[i]);
            }
        }
    }
    kr_active_turn = prev_turn;
    sslots[0] = NULL;
    sslots[1] = NULL;
    kr_active_sched_frame = prev_frame;
    kr_active_sched_cap = prev_cap;
    kr_active_sched_len = prev_len;
    kr_active_sched_cursor = prev_cursor;
    if (final_status == 71) return 71;
    int32_t cl = kr_leave_v1(ctx, &sched_frame.hdr);
    return cl == 0 ? final_status : kr_fatal_v1(ctx);
}

/* ======================== Controlled Stack Exhaustion (E3.1) ======================== */
/*
 * Computes a deterministic stack red-zone floor at startup from the OS RLIMIT_STACK
 * (bounded at 8 MiB when unlimited) while keeping Cranelift inline probestack and OS
 * guard pages fully enabled as defense-in-depth.
 *
 * Platform port note (Windows): replace getrlimit with GetCurrentThreadStackLimits.
 */
static uintptr_t kr_stack_limit = 0;

static void kr_init_stack_limit(const void *stack_anchor) {
    uintptr_t top = (uintptr_t)stack_anchor;
    size_t budget = (size_t)8 * 1024 * 1024;
    struct rlimit rl;
    if (getrlimit(RLIMIT_STACK, &rl) == 0 && rl.rlim_cur != RLIM_INFINITY && rl.rlim_cur > 0) {
        if ((size_t)rl.rlim_cur < budget) {
            budget = (size_t)rl.rlim_cur;
        }
    }
    size_t redzone = budget > ((size_t)256 * 1024) ? ((size_t)128 * 1024) : (budget / 4);
    size_t usable = budget > redzone ? (budget - redzone) : 0;
    kr_stack_limit = (top > usable) ? (top - usable) : 0;
}

int32_t kr_check_stack_v1(struct Context *ctx, uint64_t sp, uint64_t at) {
    if (kr_stack_limit != 0 && (uintptr_t)sp < kr_stack_limit) {
        static const unsigned char msg[] = "stack overflow: call stack limit exceeded";
        return kr_fail_msg_v1(ctx, msg, sizeof(msg) - 1, at);
    }
    return 0;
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
    volatile unsigned char stack_anchor = 0;
    kr_init_stack_limit((const void *)&stack_anchor);
    if (signal(SIGPIPE, SIG_IGN) == SIG_ERR) return 71;
    int32_t status = kr_runtime_v1(UINT64_C(64) * 1024 * 1024, run);
    if (status == 71) fputs("fatal runtime invariant failure\n", stderr);
    return status;
}
