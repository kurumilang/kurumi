#![cfg(all(target_os = "linux", target_arch = "x86_64", target_env = "gnu"))]

use std::{fs, path::Path, process::Command};

#[test]
fn async_frame_bounds_wakeups_and_scope_teardown() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("async-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("support.c"), kurumi_native::SUPPORT).unwrap();
    fs::write(dir.join("libkurumi.a"), kurumi_native::RUNTIME).unwrap();
    fs::write(
        dir.join("test.c"),
        r#"
#include "support.c"
#include <assert.h>

static struct { struct Frame hdr; void *roots[5]; } f;
static const uint64_t empty[7] = {0};

static int32_t pending(struct Context *ctx, void *task, int64_t *status) {
    *status = 0;
    return 0;
}

static int32_t finish_root(struct Context *ctx, void *task, int64_t *status) {
    /* Keep an independent GC root so teardown remains observable. */
    assert(!kr_task_new_v1(ctx, &f.hdr, 1, (uintptr_t)pending, empty, NULL, NULL));
    /* Force a grow, then free two nonadjacent entries in reverse order. */
    for (int i = 1; i < 40; ++i) {
        assert(!kr_task_new_v1(ctx, &f.hdr, 2, (uintptr_t)pending, empty, NULL, NULL));
    }
    assert(kr_active_sched_len == 40);
    void **items = kr_obj_ptrs(kr_frame_slots(kr_active_sched_frame)[1]);
    assert(kr_task_cancel_v1(items[33]));
    kr_task_clear_active(items, 33);
    assert(kr_task_cancel_v1(items[2]));
    kr_task_clear_active(items, 2);
    assert(!kr_task_new_v1(ctx, &f.hdr, 3, (uintptr_t)pending, empty, NULL, NULL));
    assert(!kr_task_new_v1(ctx, &f.hdr, 4, (uintptr_t)pending, empty, NULL, NULL));
    items = kr_obj_ptrs(kr_frame_slots(kr_active_sched_frame)[1]);
    assert(items[2] == f.roots[3] && items[33] == f.roots[4]);
    assert(kr_active_sched_len == 40);
    *status = 1;
    return kr_task_complete_v1(task, NULL, 0, NULL, 0);
}

int32_t kr_main_v1(struct Context *ctx, void *out) {
    alarm(10);
    assert(!kr_enter_v1(ctx, &f.hdr, 5));
    assert(!kr_task_new_v1(ctx, &f.hdr, 0, (uintptr_t)finish_root, empty, NULL, NULL));
    assert(!kr_task_block_on_v1(ctx, f.roots[0]));
    assert(kr_task_state_v1(f.roots[0]) == -2);
    assert(kr_task_state_v1(f.roots[1]) == -1);
    assert(!kr_task_cancel_v1(f.roots[1]));
    assert(kr_active_sched_cursor == 0);
    assert(kr_task_state_v1(f.roots[3]) == -1 && kr_task_state_v1(f.roots[4]) == -1);

    uint64_t cfg[] = {1, 1, 1, 1, 1, 1, 0};
    uint64_t word = 42, dst = 99;
    void *ref = f.roots[0], *managed_dst = NULL;
    assert(!kr_task_new_v1(ctx, &f.hdr, 2, (uintptr_t)pending, cfg, &word, &ref));
    void *task = f.roots[2];
    cfg[4] = 2;
    assert(kr_task_new_v1(ctx, &f.hdr, 2, (uintptr_t)pending, cfg, &word, &ref) == 70);
    assert(task == f.roots[2]);
    assert(kr_task_load_local_v1(task, &dst, UINT64_MAX, 1, NULL, 0, 0) == 70);
    assert(kr_task_load_local_v1(task, &dst, 0, 1, &managed_dst, 1, 1) == 70);
    assert(dst == 99 && managed_dst == NULL);
    assert(kr_task_save_frame_v1(task, 1, ref, &dst, 1, &ref, 2) == 70);
    assert(!kr_task_child_v1(task) && kr_task_state_v1(task) == 0);
    assert(!kr_task_load_local_v1(task, &dst, 0, 1, &managed_dst, 0, 1));
    assert(dst == 42 && managed_dst == ref);
    assert(kr_task_take_result_v1(task, &dst, 1, &managed_dst, 1) == 70);
    assert(kr_task_complete_v1(task, &word, 1, &ref, 2) == 70);
    assert(!kr_task_complete_v1(task, &word, 1, &ref, 1));
    assert(kr_task_take_result_v1(task, &dst, 2, &managed_dst, 1) == 70);
    assert(!kr_task_take_result_v1(task, &dst, 1, &managed_dst, 1));
    assert(dst == 42 && managed_dst == ref);

    /* A chain longer than both historical cutoffs must reach its leaf. */
    kr_active_turn = ++kr_next_turn;
    assert(!kr_task_yield_v1(ctx, &f.hdr, 3, 0));
    void *leaf = f.roots[3];
    int64_t status;
    assert(!kr_task_poll_v1(ctx, leaf, &status) && status == 0);
    for (int i = 0; i < 1030; ++i) {
        assert(!kr_task_new_v1(ctx, &f.hdr, 4, (uintptr_t)pending, empty, NULL, NULL));
        assert(!kr_task_save_frame_v1(f.roots[4], 1, f.roots[3], NULL, 0, NULL, 0));
        f.roots[3] = f.roots[4];
        assert(!kr_task_poll_v1(ctx, f.roots[3], &status) && status == 0);
    }
    int has_due = 0, has_yield = 0;
    uint64_t due = 0;
    kr_task_find_min_due(f.roots[3], &has_due, &due, &has_yield);
    assert(has_yield && !has_due);
    assert(kr_task_cancel_v1(f.roots[3]));
    assert(kr_task_state_v1(leaf) == -1);
    assert(!kr_task_child_v1(f.roots[3]));
    assert(kr_task_complete_v1(f.roots[3], NULL, 0, NULL, 0) == 70);

    assert(!kr_task_new_v1(ctx, &f.hdr, 4, (uintptr_t)pending, empty, NULL, NULL));
    task = f.roots[4];
    assert(!kr_task_save_frame_v1(task, 1, task, NULL, 0, NULL, 0));
    assert(!kr_task_poll_v1(ctx, task, &status) && status == 0);
    has_yield = 0;
    kr_task_find_min_due(task, &has_due, &due, &has_yield);
    assert(!has_due && !has_yield);
    assert(kr_task_cancel_v1(task));
    kr_active_turn = 0;
    return kr_leave_v1(ctx, &f.hdr);
}
"#,
    )
    .unwrap();
    let build = Command::new("/usr/bin/cc")
        .args(["-O2", "test.c", "libkurumi.a", "-lm", "-o", "app"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let run = Command::new(dir.join("app")).env_clear().output().unwrap();
    assert!(run.status.success(), "{run:?}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn async_leaf_tasks_register_and_complete_on_scheduler_turns() {
    let dir =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("async-leaf-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("support.c"), kurumi_native::SUPPORT).unwrap();
    fs::write(dir.join("libkurumi.a"), kurumi_native::RUNTIME).unwrap();
    fs::write(
        dir.join("test.c"),
        r#"
#include "support.c"
#include <assert.h>

static struct { struct Frame hdr; void *roots[3]; } f;
static const uint64_t empty[7] = {0};
static void *leaf_timer, *leaf_yield;
static int root_started;

static int32_t root_poll(struct Context *ctx, void *task, int64_t *status) {
    if (!root_started) {
        root_started = 1;
        assert(!kr_task_sleep_v1(ctx, &f.hdr, 1, 5, 0));
        leaf_timer = f.roots[1];
        assert(!kr_task_yield_v1(ctx, &f.hdr, 2, 0));
        leaf_yield = f.roots[2];
        assert(kr_task_state_v1(leaf_timer) == 0);
        assert(kr_task_state_v1(leaf_yield) == 0);
        assert(kr_active_sched_len == 2);
        void **items = kr_obj_ptrs(kr_frame_slots(kr_active_sched_frame)[1]);
        assert(items[0] == leaf_timer && items[1] == leaf_yield);
        *status = 0;
        return 0;
    }
    if (kr_task_state_v1(leaf_timer) == -2 && kr_task_state_v1(leaf_yield) == -2) {
        *status = 1;
        return kr_task_complete_v1(task, NULL, 0, NULL, 0);
    }
    *status = 0;
    return 0;
}

int32_t kr_main_v1(struct Context *ctx, void *out) {
    (void)out;
    alarm(10);
    assert(!kr_enter_v1(ctx, &f.hdr, 3));
    assert(!kr_task_new_v1(ctx, &f.hdr, 0, (uintptr_t)root_poll, empty, NULL, NULL));
    assert(!kr_task_block_on_v1(ctx, f.roots[0]));
    assert(kr_task_state_v1(f.roots[0]) == -2);
    assert(kr_task_state_v1(leaf_timer) == -2);
    assert(kr_task_state_v1(leaf_yield) == -2);
    assert(!kr_active_sched_frame && kr_active_sched_len == 0 &&
           kr_active_sched_cursor == 0);
    return kr_leave_v1(ctx, &f.hdr);
}
"#,
    )
    .unwrap();
    let build = Command::new("/usr/bin/cc")
        .args(["-O2", "test.c", "libkurumi.a", "-lm", "-o", "app"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(build.status.success(), "{build:?}");
    let run = Command::new(dir.join("app")).env_clear().output().unwrap();
    assert!(run.status.success(), "{run:?}");
    fs::remove_dir_all(dir).unwrap();
}
