use super::{LayoutLimits, TextWorkspace, WorkspaceCapacity, WorkspaceError};

fn symbolic_limits() -> LayoutLimits {
    let text_bytes: usize = kani::any();
    let runs: usize = kani::any();
    let glyphs: usize = kani::any();
    let scratch_glyphs: usize = kani::any();
    let lines: usize = kani::any();
    let memory_bytes: usize = kani::any();
    kani::assume(text_bytes <= 6 && runs <= 2 && glyphs <= 2 && scratch_glyphs <= 2 && lines <= 2);

    LayoutLimits {
        text_bytes,
        runs,
        glyphs,
        scratch_glyphs,
        lines,
        memory_bytes,
    }
}

fn check_unbounded_prepare(limits: LayoutLimits, text: &str, char_count: usize) {
    let needed_glyphs = char_count.min(limits.glyphs);
    let mut ws = TextWorkspace::new(limits);
    assert_eq!(ws.resident_bytes(), 0);
    match ws.prepare(text) {
        Ok(()) => {
            assert!(ws.resident_bytes() <= ws.limits().memory_bytes);
            assert!(ws.initial_glyphs.len() >= needed_glyphs);
        }
        Err(WorkspaceError::MemoryLimit { required, limit }) => {
            assert_eq!(limit, limits.memory_bytes);
            assert!(required > limit);
            assert!(ws.resident_bytes() <= limits.memory_bytes);
        }
        Err(WorkspaceError::Allocation) => {}
        Err(_) => unreachable!("unbounded prepare only fails on MemoryLimit or Allocation"),
    }
}

fn check_bounded_prepare(
    ws: &mut TextWorkspace,
    limits: LayoutLimits,
    cap: WorkspaceCapacity,
    text: &str,
    char_count: usize,
) {
    let needed_glyphs = char_count.min(limits.glyphs);
    // `prepare`'s O(1) fast-out must never bypass `GlyphLimit` or `MemoryLimit`.
    match ws.prepare(text) {
        Ok(()) => {
            assert!(needed_glyphs <= cap.glyphs);
            assert!(ws.initial_glyphs.len() >= needed_glyphs);
            assert!(ws.resident_bytes() <= ws.limits().memory_bytes);
        }
        Err(WorkspaceError::GlyphLimit { required, limit }) => {
            assert_eq!(limit, cap.glyphs);
            assert_eq!(required, needed_glyphs);
            assert!(needed_glyphs > cap.glyphs);
        }
        Err(WorkspaceError::MemoryLimit { required, limit }) => {
            assert_eq!(limit, ws.limits().memory_bytes);
            assert!(required > limit);
        }
        Err(WorkspaceError::Allocation) => {}
        Err(_) => unreachable!("unexpected error from bounded prepare"),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_workspace_unbounded_prepare_and_memory_limit() {
    let limits = symbolic_limits();
    let tag: u8 = kani::any();
    kani::assume(tag < 4);
    match tag {
        0 => check_unbounded_prepare(limits, "", 0),
        1 => check_unbounded_prepare(limits, "a", 1),
        2 => check_unbounded_prepare(limits, "ab", 2),
        _ => check_unbounded_prepare(limits, "中", 1),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_workspace_bounded_reserve_and_memory_limit() {
    let text_bytes: usize = kani::any();
    let runs: usize = kani::any();
    let glyphs: usize = kani::any();
    let scratch_glyphs: usize = kani::any();
    let lines: usize = kani::any();
    let memory_bytes: usize = kani::any();
    kani::assume(text_bytes <= 4 && runs <= 1 && glyphs <= 1 && scratch_glyphs <= 1 && lines <= 1);
    let limits = LayoutLimits {
        text_bytes,
        runs,
        glyphs,
        scratch_glyphs,
        lines,
        memory_bytes,
    };

    let cap_runs: usize = kani::any();
    let cap_glyphs: usize = kani::any();
    let cap_scratch: usize = kani::any();
    let cap_lines: usize = kani::any();
    kani::assume(cap_runs <= 1 && cap_glyphs <= 1 && cap_scratch <= 1 && cap_lines <= 1);

    let cap = WorkspaceCapacity {
        runs: cap_runs,
        glyphs: cap_glyphs,
        scratch_glyphs: cap_scratch,
        lines: cap_lines,
    };

    match TextWorkspace::try_new_bounded(limits, cap) {
        Ok(mut ws) => {
            assert!(cap.runs <= limits.runs);
            assert!(cap.glyphs <= limits.glyphs);
            assert!(cap.scratch_glyphs <= limits.scratch_glyphs);
            assert!(cap.lines <= limits.lines);

            let resident = ws.resident_bytes();
            assert!(resident <= limits.memory_bytes);

            let new_limit: usize = kani::any();
            match ws.set_memory_limit(new_limit) {
                Ok(()) => {
                    assert!(new_limit >= resident);
                    assert_eq!(ws.limits().memory_bytes, new_limit);
                    assert!(ws.resident_bytes() <= ws.limits().memory_bytes);
                }
                Err(WorkspaceError::MemoryLimit { required, limit }) => {
                    assert!(new_limit < resident);
                    assert_eq!(required, resident);
                    assert_eq!(limit, new_limit);
                    assert_eq!(ws.limits().memory_bytes, limits.memory_bytes);
                }
                Err(_) => unreachable!("set_memory_limit only returns MemoryLimit"),
            }
        }
        Err(WorkspaceError::RunLimit { required, limit }) => {
            assert!(cap.runs > limits.runs && required == cap.runs && limit == limits.runs);
        }
        Err(WorkspaceError::GlyphLimit { required, limit }) => {
            assert!(cap.glyphs > limits.glyphs && required == cap.glyphs && limit == limits.glyphs);
        }
        Err(WorkspaceError::ScratchLimit { required, limit }) => {
            assert!(
                cap.scratch_glyphs > limits.scratch_glyphs
                    && required == cap.scratch_glyphs
                    && limit == limits.scratch_glyphs
            );
        }
        Err(WorkspaceError::LineLimit { required, limit }) => {
            assert!(cap.lines > limits.lines && required == cap.lines && limit == limits.lines);
        }
        Err(WorkspaceError::MemoryLimit { required, limit }) => {
            assert_eq!(limit, limits.memory_bytes);
            assert!(required > limit);
        }
        Err(WorkspaceError::Allocation) => {}
        Err(_) => unreachable!("unexpected error from try_new_bounded"),
    }
}

#[kani::proof]
#[kani::unwind(5)]
fn proof_workspace_bounded_prepare_respects_limits() {
    let cap_glyphs: usize = kani::any();
    let lim_glyphs: usize = kani::any();
    let memory_bytes: usize = kani::any();
    kani::assume(cap_glyphs <= 2 && lim_glyphs >= cap_glyphs && lim_glyphs <= 2);

    let limits = LayoutLimits {
        text_bytes: 6,
        runs: 0,
        glyphs: lim_glyphs,
        scratch_glyphs: 0,
        lines: 0,
        memory_bytes,
    };
    let cap = WorkspaceCapacity {
        runs: 0,
        glyphs: cap_glyphs,
        scratch_glyphs: 0,
        lines: 0,
    };

    let Ok(mut ws) = TextWorkspace::try_new_bounded(limits, cap) else {
        return;
    };
    assert!(ws.resident_bytes() <= limits.memory_bytes);

    let tag: u8 = kani::any();
    kani::assume(tag < 3);
    match tag {
        0 => check_bounded_prepare(&mut ws, limits, cap, "", 0),
        1 => check_bounded_prepare(&mut ws, limits, cap, "ab", 2),
        _ => check_bounded_prepare(&mut ws, limits, cap, "中", 1),
    }
}
