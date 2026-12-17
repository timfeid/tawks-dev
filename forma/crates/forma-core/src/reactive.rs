use slotmap::{new_key_type, SecondaryMap, SlotMap};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::marker::PhantomData;
use std::rc::Rc;

new_key_type! {
    pub struct SignalId;
    pub struct EffectId;
    pub struct ScopeId;
}

/// An 8-byte `Copy` reactive handle backed by the thread-local arena.
/// `Copy` even when `T` is `String`, `Vec<U>`, etc.
pub struct Signal<T: 'static> {
    id: SignalId,
    _marker: PhantomData<fn() -> T>,
}

impl<T: 'static> Copy for Signal<T> {}
impl<T: 'static> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: 'static> std::fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Signal").field(&self.id).finish()
    }
}

/// A cached, lazily-notifying derived value (`Copy` handle).
pub struct Memo<T: 'static> {
    signal: Signal<T>,
    effect: EffectId,
}

impl<T: 'static> Copy for Memo<T> {}
impl<T: 'static> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

/// Prop that accepts either a static value or a reactive getter.
pub enum Prop<T: 'static> {
    Static(T),
    Dynamic(Rc<dyn Fn() -> T>),
}

impl<T: 'static> Clone for Prop<T>
where
    T: Clone,
{
    fn clone(&self) -> Self {
        match self {
            Prop::Static(v) => Prop::Static(v.clone()),
            Prop::Dynamic(f) => Prop::Dynamic(f.clone()),
        }
    }
}

impl<T: Clone + 'static> Prop<T> {
    pub fn get(&self) -> T {
        match self {
            Prop::Static(v) => v.clone(),
            Prop::Dynamic(f) => f(),
        }
    }

    pub fn is_dynamic(&self) -> bool {
        matches!(self, Prop::Dynamic(_))
    }
}

impl<T: 'static> From<T> for Prop<T> {
    fn from(value: T) -> Self {
        Prop::Static(value)
    }
}

impl From<&str> for Prop<String> {
    fn from(value: &str) -> Self {
        Prop::Static(value.to_string())
    }
}

struct EffectEntry {
    run: Rc<dyn Fn()>,
    is_memo: bool,
    depth: u32,
    sources: Vec<SignalId>,
    alive: bool,
}

struct ScopeEntry {
    parent: Option<ScopeId>,
    children: Vec<ScopeId>,
    signals: Vec<SignalId>,
    effects: Vec<EffectId>,
    cleanups: Vec<Box<dyn FnOnce()>>,
    contexts: HashMap<TypeId, Rc<dyn Any>>,
}

struct Runtime {
    values: SlotMap<SignalId, Rc<RefCell<Box<dyn Any>>>>,
    subscribers: SecondaryMap<SignalId, Vec<EffectId>>,
    effects: SlotMap<EffectId, EffectEntry>,
    scopes: SlotMap<ScopeId, ScopeEntry>,
    observer_stack: Vec<EffectId>,
    scope_stack: Vec<ScopeId>,
    batch_depth: usize,
    pending_effects: Vec<EffectId>,
    pending_set: HashSet<EffectId>,
    flushing: bool,
}

impl Runtime {
    fn new() -> Self {
        let mut scopes = SlotMap::with_key();
        let root = scopes.insert(ScopeEntry {
            parent: None,
            children: Vec::new(),
            signals: Vec::new(),
            effects: Vec::new(),
            cleanups: Vec::new(),
            contexts: HashMap::new(),
        });
        Self {
            values: SlotMap::with_key(),
            subscribers: SecondaryMap::new(),
            effects: SlotMap::with_key(),
            scopes,
            observer_stack: Vec::new(),
            scope_stack: vec![root],
            batch_depth: 0,
            pending_effects: Vec::new(),
            pending_set: HashSet::new(),
            flushing: false,
        }
    }

    fn current_scope(&self) -> Option<ScopeId> {
        self.scope_stack.last().copied()
    }
}

thread_local! {
    static RT: RefCell<Runtime> = RefCell::new(Runtime::new());
}

/// Reset the thread-local reactive runtime (handy for tests).
pub fn reset_runtime() {
    RT.with(|rt| {
        *rt.borrow_mut() = Runtime::new();
    });
}

/// Provide a typed value in the current Owner Scope (walked up by `use_context`).
pub fn provide_context<T: 'static>(value: T) {
    RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        if let Some(scope) = rt.current_scope() {
            if let Some(entry) = rt.scopes.get_mut(scope) {
                entry.contexts.insert(TypeId::of::<T>(), Rc::new(value));
            }
        }
    });
}

/// Look up a typed value provided in the current or any ancestor Owner Scope.
pub fn use_context<T: Clone + 'static>() -> Option<T> {
    RT.with(|rt| {
        let rt = rt.borrow();
        let mut cur = rt.current_scope();
        while let Some(scope) = cur {
            let entry = rt.scopes.get(scope)?;
            if let Some(v) = entry.contexts.get(&TypeId::of::<T>()) {
                return v.downcast_ref::<T>().cloned();
            }
            cur = entry.parent;
        }
        None
    })
}

/// Create a new child Owner Scope under the current scope.
pub fn create_scope() -> ScopeId {
    RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        let parent = rt.current_scope();
        let id = rt.scopes.insert(ScopeEntry {
            parent,
            children: Vec::new(),
            signals: Vec::new(),
            effects: Vec::new(),
            cleanups: Vec::new(),
            contexts: HashMap::new(),
        });
        if let Some(p) = parent {
            if let Some(pe) = rt.scopes.get_mut(p) {
                pe.children.push(id);
            }
        }
        id
    })
}

/// Run `f` with `scope` active so all created signals, effects, and cleanups belong to it.
pub fn with_scope<R>(scope: ScopeId, f: impl FnOnce() -> R) -> R {
    RT.with(|rt| rt.borrow_mut().scope_stack.push(scope));
    let out = f();
    RT.with(|rt| rt.borrow_mut().scope_stack.pop());
    out
}

/// Register a cleanup callback on the current Owner Scope.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        if let Some(scope) = rt.current_scope() {
            if let Some(entry) = rt.scopes.get_mut(scope) {
                entry.cleanups.push(Box::new(f));
            }
        }
    });
}

/// Dispose a scope and recursively drop all owned child scopes, signals, effects, and cleanups.
pub fn dispose_scope(scope: ScopeId) {
    // Detach children first and dispose bottom-up so child effects/cleanups never observe
    // already-removed parent signals during teardown.
    let children = RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        rt.scopes
            .get_mut(scope)
            .map(|e| std::mem::take(&mut e.children))
            .unwrap_or_default()
    });
    for child in children {
        dispose_scope(child);
    }

    let cleanups = RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        let Some(entry) = rt.scopes.remove(scope) else {
            return Vec::new();
        };
        if let Some(parent) = entry.parent {
            if let Some(pe) = rt.scopes.get_mut(parent) {
                pe.children.retain(|&c| c != scope);
            }
        }
        for eff_id in entry.effects {
            rt.pending_set.remove(&eff_id);
            rt.pending_effects.retain(|&e| e != eff_id);
            if let Some(eff) = rt.effects.remove(eff_id) {
                for src in eff.sources {
                    if let Some(subs) = rt.subscribers.get_mut(src) {
                        subs.retain(|&e| e != eff_id);
                    }
                }
            }
        }
        for sig_id in entry.signals {
            rt.values.remove(sig_id);
            rt.subscribers.remove(sig_id);
        }
        entry.cleanups
    });

    for cleanup in cleanups {
        cleanup();
    }
}

/// Create a reactive `Signal<T>` owned by the current scope.
pub fn create_signal<T: 'static>(initial: T) -> Signal<T> {
    RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        let id = rt
            .values
            .insert(Rc::new(RefCell::new(Box::new(initial) as Box<dyn Any>)));
        rt.subscribers.insert(id, Vec::new());
        if let Some(scope) = rt.current_scope() {
            if let Some(se) = rt.scopes.get_mut(scope) {
                se.signals.push(id);
            }
        }
        Signal {
            id,
            _marker: PhantomData,
        }
    })
}

impl<T: 'static> Signal<T> {
    /// Zero-clone reactive read: subscribes the active observer and passes `&T` to `f`.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let cell = RT.with(|rt| {
            let mut rt = rt.borrow_mut();
            if let Some(&obs) = rt.observer_stack.last() {
                if let Some(subs) = rt.subscribers.get_mut(self.id) {
                    if !subs.contains(&obs) {
                        subs.push(obs);
                    }
                }
                if let Some(eff) = rt.effects.get_mut(obs) {
                    if !eff.sources.contains(&self.id) {
                        eff.sources.push(self.id);
                    }
                }
            }
            rt.values
                .get(self.id)
                .cloned()
                .expect("attempted to read a disposed Signal")
        });
        let borrow = cell.borrow();
        let val = borrow.downcast_ref::<T>().expect("Signal type mismatch");
        f(val)
    }

    /// Read without tracking dependencies.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.try_with_untracked(f)
            .expect("attempted to read a disposed Signal")
    }

    /// Safely read without tracking dependencies, returning `None` if the signal's scope was disposed.
    pub fn try_with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        let cell = RT.with(|rt| rt.borrow().values.get(self.id).cloned())?;
        let borrow = cell.borrow();
        let val = borrow.downcast_ref::<T>().expect("Signal type mismatch");
        Some(f(val))
    }

    /// Returns true while the owner scope holding this signal is still alive.
    pub fn is_alive(&self) -> bool {
        RT.with(|rt| rt.borrow().values.contains_key(self.id))
    }

    /// Replace value and notify subscribers (safely no-ops if the signal's scope was already disposed).
    pub fn set(&self, value: T) {
        self.update(|slot| *slot = value);
    }

    /// Mutate value in-place and notify subscribers (safely no-ops if the signal's scope was already disposed).
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        let Some(cell) = RT.with(|rt| rt.borrow().values.get(self.id).cloned()) else {
            return;
        };
        {
            let mut borrow = cell.borrow_mut();
            let val = borrow.downcast_mut::<T>().expect("Signal type mismatch");
            f(val);
        }
        notify_signal(self.id);
    }
}

impl<T: Clone + 'static> Signal<T> {
    pub fn get(&self) -> T {
        self.with(|v| v.clone())
    }

    pub fn try_get(&self) -> Option<T> {
        let cell = RT.with(|rt| rt.borrow().values.get(self.id).cloned())?;
        let borrow = cell.borrow();
        borrow.downcast_ref::<T>().cloned()
    }

    pub fn get_untracked(&self) -> T {
        self.with_untracked(|v| v.clone())
    }
}

/// Typed assignment helper emitted by the `.forma` compiler so `rustc` reports
/// `expected i32, found &str` instead of `expected Signal<i32>`.
#[inline]
pub fn forma_assign<T: 'static>(signal: &Signal<T>, value: T) {
    signal.set(value);
}

/// Create a cached derived value (`Memo<T>`). Only notifies downstream if `new != old`.
pub fn create_memo<T: PartialEq + Clone + 'static>(f: impl Fn() -> T + 'static) -> Memo<T> {
    let initial = {
        let sig_holder: Rc<RefCell<Option<Signal<T>>>> = Rc::new(RefCell::new(None));
        let f = Rc::new(f);
        let f_clone = f.clone();
        let holder_clone = sig_holder.clone();

        let eff_id = register_effect(
            true,
            Rc::new(move || {
                if let Some(sig) = *holder_clone.borrow() {
                    if !sig.is_alive() {
                        return;
                    }
                }
                let next = f_clone();
                let mut h = holder_clone.borrow_mut();
                if let Some(sig) = *h {
                    if let Some(changed) = sig.try_with_untracked(|old| *old != next) {
                        if changed {
                            sig.set(next);
                        }
                    }
                } else {
                    *h = Some(create_signal(next));
                }
            }),
        );
        run_effect_now(eff_id);
        let signal = sig_holder.borrow().expect("memo failed to initialize");
        (signal, eff_id)
    };

    Memo {
        signal: initial.0,
        effect: initial.1,
    }
}

impl<T: 'static> Memo<T> {
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.signal.with(f)
    }

    pub fn effect_id(&self) -> EffectId {
        self.effect
    }
}

impl<T: Clone + 'static> Memo<T> {
    pub fn get(&self) -> T {
        self.signal.get()
    }
}

/// Create a reactive effect that runs immediately and re-runs whenever its dependencies change.
pub fn create_effect(f: impl Fn() + 'static) -> EffectId {
    let id = register_effect(false, Rc::new(f));
    run_effect_now(id);
    id
}

/// Batch multiple signal writes so effects flush once at the end.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    RT.with(|rt| rt.borrow_mut().batch_depth += 1);
    let out = f();
    let should_flush = RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        rt.batch_depth -= 1;
        rt.batch_depth == 0
    });
    if should_flush {
        flush_pending();
    }
    out
}

fn register_effect(is_memo: bool, run: Rc<dyn Fn()>) -> EffectId {
    RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        let depth = rt.observer_stack.len() as u32 + if is_memo { 0 } else { 1000 };
        let id = rt.effects.insert(EffectEntry {
            run,
            is_memo,
            depth,
            sources: Vec::new(),
            alive: true,
        });
        if let Some(scope) = rt.current_scope() {
            if let Some(se) = rt.scopes.get_mut(scope) {
                se.effects.push(id);
            }
        }
        id
    })
}

fn run_effect_now(id: EffectId) {
    let run_fn = RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        let Some(eff) = rt.effects.get_mut(id) else {
            return None;
        };
        if !eff.alive {
            return None;
        }
        let old_sources = std::mem::take(&mut eff.sources);
        let run = eff.run.clone();
        for src in old_sources {
            if let Some(subs) = rt.subscribers.get_mut(src) {
                subs.retain(|&e| e != id);
            }
        }
        rt.observer_stack.push(id);
        Some(run)
    });

    if let Some(run) = run_fn {
        run();
        RT.with(|rt| {
            rt.borrow_mut().observer_stack.pop();
        });
    }
}

fn notify_signal(id: SignalId) {
    let should_flush = RT.with(|rt| {
        let mut rt = rt.borrow_mut();
        let current_obs = rt.observer_stack.last().copied();
        let subs: Vec<EffectId> = rt.subscribers.get(id).cloned().unwrap_or_default();
        for eff_id in subs {
            // Match Svelte 5 / SolidJS: writing a signal read during the same effect run
            // does not infinitely re-queue the currently executing effect.
            if current_obs == Some(eff_id) {
                continue;
            }
            if rt.pending_set.insert(eff_id) {
                rt.pending_effects.push(eff_id);
            }
        }
        rt.batch_depth == 0 && !rt.flushing
    });

    if should_flush {
        flush_pending();
    }
}

fn flush_pending() {
    RT.with(|rt| rt.borrow_mut().flushing = true);

    let mut iters = 0usize;
    const MAX_FLUSH_ITERS: usize = 1024;
    loop {
        iters += 1;
        if iters > MAX_FLUSH_ITERS {
            RT.with(|rt| {
                let mut rt = rt.borrow_mut();
                rt.pending_effects.clear();
                rt.pending_set.clear();
            });
            break;
        }
        let next = RT.with(|rt| {
            let mut rt = rt.borrow_mut();
            if rt.pending_effects.is_empty() {
                return None;
            }
            let mut best_idx = 0;
            let mut best_key = (true, u32::MAX);
            for (i, &eid) in rt.pending_effects.iter().enumerate() {
                let key = rt
                    .effects
                    .get(eid)
                    .map(|e| (!e.is_memo, e.depth))
                    .unwrap_or((true, u32::MAX));
                if key < best_key {
                    best_key = key;
                    best_idx = i;
                }
            }
            let eid = rt.pending_effects.remove(best_idx);
            rt.pending_set.remove(&eid);
            Some(eid)
        });

        match next {
            Some(eid) => run_effect_now(eid),
            None => break,
        }
    }

    RT.with(|rt| rt.borrow_mut().flushing = false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn diamond_dependency_is_glitch_free() {
        reset_runtime();
        let a = create_signal(1);
        let b = create_memo(move || a.get() * 2);
        let c = create_memo(move || a.get() * 3);

        let runs = Rc::new(Cell::new(0));
        let last_sum = Rc::new(Cell::new(0));
        let runs_c = runs.clone();
        let sum_c = last_sum.clone();

        create_effect(move || {
            runs_c.set(runs_c.get() + 1);
            sum_c.set(b.get() + c.get());
        });

        assert_eq!(runs.get(), 1);
        assert_eq!(last_sum.get(), 5);

        a.set(10);
        assert_eq!(runs.get(), 2);
        assert_eq!(last_sum.get(), 50);
    }

    #[test]
    fn scope_disposal_stops_effects() {
        reset_runtime();
        let count = create_signal(0);
        let runs = Rc::new(Cell::new(0));
        let runs_c = runs.clone();

        let child = create_scope();
        with_scope(child, || {
            create_effect(move || {
                let _ = count.get();
                runs_c.set(runs_c.get() + 1);
            });
        });

        assert_eq!(runs.get(), 1);
        count.set(1);
        assert_eq!(runs.get(), 2);

        dispose_scope(child);
        count.set(2);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn context_walks_owner_tree() {
        reset_runtime();
        provide_context(42i32);
        let child = create_scope();
        let val = with_scope(child, || use_context::<i32>());
        assert_eq!(val, Some(42));
    }

    #[test]
    fn disposing_child_scope_during_parent_flush_never_panics() {
        reset_runtime();
        let open = create_signal(true);
        let child_scope: Rc<RefCell<Option<ScopeId>>> = Rc::new(RefCell::new(None));
        let child_sig_holder: Rc<RefCell<Option<Signal<i32>>>> = Rc::new(RefCell::new(None));

        let cs = create_scope();
        *child_scope.borrow_mut() = Some(cs);
        let holder_c = child_sig_holder.clone();
        with_scope(cs, || {
            let local = create_signal(10);
            *holder_c.borrow_mut() = Some(local);
            let m = create_memo(move || {
                if open.get() {
                    local.get() + 1
                } else {
                    0
                }
            });
            create_effect(move || {
                let _ = m.get();
            });
        });

        let cs_c = child_scope.clone();
        create_effect(move || {
            if !open.get() {
                if let Some(id) = cs_c.borrow_mut().take() {
                    dispose_scope(id);
                }
            }
        });

        // Flip `open` -> flushes parent effect which disposes child scope containing memo + local signal.
        open.set(false);
        let disposed_sig = child_sig_holder.borrow().unwrap();
        assert!(!disposed_sig.is_alive());
        assert_eq!(disposed_sig.try_get(), None);
        assert_eq!(disposed_sig.try_with_untracked(|v| *v), None);
    }
}
