#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEventKind {
    Down,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhysicalKey {
    Tab,
    Backtick,
    Escape,
    LeftAlt,
    RightAlt,
    GenericAlt,
    LeftShift,
    RightShift,
    GenericShift,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyntheticOp {
    ReleaseAlt,
    /// Unassigned key (0xE8) prevents browser menu bars from activating on Alt release.
    TapMenuMaskKey,
    HoldCtrl,
    ReleaseCtrl,
    /// Ctrl+PageDown always advances sequentially (Tab 1 -> 2 -> 3), bypassing Firefox MRU order.
    TapNextTab,
    /// Ctrl+PageUp always moves backward sequentially; callers release Shift around it so Firefox does not reorder tabs.
    TapPrevTab,
    ReleaseLeftShift,
    PressLeftShift,
    ReleaseRightShift,
    PressRightShift,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppSwitchAction {
    None,
    Step { reverse: bool },
    Commit,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookOutcome {
    pub suppress: bool,
    pub ops: Vec<SyntheticOp>,
    pub app_switch: AppSwitchAction,
}

impl HookOutcome {
    pub fn pass_through() -> Self {
        Self {
            suppress: false,
            ops: Vec::new(),
            app_switch: AppSwitchAction::None,
        }
    }

    pub fn suppress_only() -> Self {
        Self {
            suppress: true,
            ops: Vec::new(),
            app_switch: AppSwitchAction::None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct KeyboardStateMachine {
    enabled: bool,
    left_alt_down: bool,
    right_alt_down: bool,
    left_shift_down: bool,
    right_shift_down: bool,
    ctrl_held_down: bool,
    app_switch_active: bool,
}

impl Default for KeyboardStateMachine {
    fn default() -> Self {
        Self::new(true)
    }
}

impl KeyboardStateMachine {
    pub fn new(enabled: bool) -> Self {
        Self {
            enabled,
            left_alt_down: false,
            right_alt_down: false,
            left_shift_down: false,
            right_shift_down: false,
            ctrl_held_down: false,
            app_switch_active: false,
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    pub fn is_ctrl_held_down(&self) -> bool {
        self.ctrl_held_down
    }

    pub fn is_app_switch_active(&self) -> bool {
        self.app_switch_active
    }

    pub fn is_physical_alt_down(&self) -> bool {
        self.left_alt_down || self.right_alt_down
    }

    pub fn is_physical_shift_down(&self) -> bool {
        self.left_shift_down || self.right_shift_down
    }

    pub fn on_key_event(
        &mut self,
        key: PhysicalKey,
        kind: KeyEventKind,
        llkhf_altdown: bool,
        is_target_browser: bool,
    ) -> HookOutcome {
        match key {
            PhysicalKey::Tab => self.handle_tab(kind, llkhf_altdown, is_target_browser),
            PhysicalKey::Backtick => self.handle_backtick(kind, llkhf_altdown, is_target_browser),
            PhysicalKey::Escape => self.handle_escape(kind),
            PhysicalKey::LeftAlt => self.handle_alt_event(true, false, kind),
            PhysicalKey::RightAlt => self.handle_alt_event(false, true, kind),
            PhysicalKey::GenericAlt => self.handle_alt_event(true, true, kind),
            PhysicalKey::LeftShift => self.handle_shift_event(true, false, kind),
            PhysicalKey::RightShift => self.handle_shift_event(false, true, kind),
            PhysicalKey::GenericShift => self.handle_shift_event(true, true, kind),
            PhysicalKey::Other => HookOutcome::pass_through(),
        }
    }

    pub fn on_watchdog(&mut self, is_target_browser: bool) -> (Vec<SyntheticOp>, AppSwitchAction) {
        let mut ops = Vec::new();
        let mut app_switch = AppSwitchAction::None;

        if self.ctrl_held_down && (!self.is_physical_alt_down() || !is_target_browser) {
            ops = self.release_ctrl_ops();
        }
        if self.app_switch_active && !self.is_physical_alt_down() {
            self.app_switch_active = false;
            app_switch = AppSwitchAction::Cancel;
        }
        (ops, app_switch)
    }

    pub fn on_focus_changed(&mut self, is_target_browser: bool) -> Vec<SyntheticOp> {
        if self.ctrl_held_down && !is_target_browser {
            self.release_ctrl_ops()
        } else {
            Vec::new()
        }
    }

    pub fn set_enabled(&mut self, enabled: bool) -> (Vec<SyntheticOp>, AppSwitchAction) {
        self.enabled = enabled;
        if !enabled {
            let ops = self.release_ctrl_ops();
            let app_switch = if self.app_switch_active {
                self.app_switch_active = false;
                AppSwitchAction::Cancel
            } else {
                AppSwitchAction::None
            };
            (ops, app_switch)
        } else {
            (Vec::new(), AppSwitchAction::None)
        }
    }

    pub fn force_release(&mut self) -> (Vec<SyntheticOp>, AppSwitchAction) {
        self.left_alt_down = false;
        self.right_alt_down = false;
        self.left_shift_down = false;
        self.right_shift_down = false;
        let ops = self.release_ctrl_ops();
        let app_switch = if self.app_switch_active {
            self.app_switch_active = false;
            AppSwitchAction::Cancel
        } else {
            AppSwitchAction::None
        };
        (ops, app_switch)
    }

    fn handle_tab(
        &mut self,
        kind: KeyEventKind,
        llkhf_altdown: bool,
        is_target_browser: bool,
    ) -> HookOutcome {
        if !self.enabled {
            return HookOutcome::pass_through();
        }

        // LLKHF_ALTDOWN catches cases where the hook started while Alt was already held.
        let alt_down = self.is_physical_alt_down() || llkhf_altdown;
        if alt_down && !self.is_physical_alt_down() {
            self.left_alt_down = true;
        }

        if self.app_switch_active && alt_down {
            return match kind {
                KeyEventKind::Down => HookOutcome {
                    suppress: true,
                    ops: Vec::new(),
                    app_switch: AppSwitchAction::Step {
                        reverse: self.is_physical_shift_down(),
                    },
                },
                KeyEventKind::Up => HookOutcome::suppress_only(),
            };
        }

        if alt_down && is_target_browser {
            return match kind {
                KeyEventKind::Down => HookOutcome {
                    suppress: true,
                    ops: self.hold_ctrl_and_tab_ops(),
                    app_switch: AppSwitchAction::None,
                },
                KeyEventKind::Up => HookOutcome::suppress_only(),
            };
        }

        if kind == KeyEventKind::Up && (self.ctrl_held_down || self.app_switch_active) {
            return HookOutcome::suppress_only();
        }

        HookOutcome::pass_through()
    }

    fn handle_backtick(
        &mut self,
        kind: KeyEventKind,
        llkhf_altdown: bool,
        is_target_browser: bool,
    ) -> HookOutcome {
        if !self.enabled {
            return HookOutcome::pass_through();
        }

        let alt_down = self.is_physical_alt_down() || llkhf_altdown;
        if alt_down && !self.is_physical_alt_down() {
            self.left_alt_down = true;
        }

        if alt_down && (self.app_switch_active || is_target_browser) {
            return match kind {
                KeyEventKind::Down => {
                    let ops = if self.ctrl_held_down {
                        self.release_ctrl_ops()
                    } else {
                        Vec::new()
                    };
                    self.app_switch_active = true;
                    HookOutcome {
                        suppress: true,
                        ops,
                        app_switch: AppSwitchAction::Step {
                            reverse: self.is_physical_shift_down(),
                        },
                    }
                }
                KeyEventKind::Up => HookOutcome::suppress_only(),
            };
        }

        if kind == KeyEventKind::Up && self.app_switch_active {
            return HookOutcome::suppress_only();
        }

        HookOutcome::pass_through()
    }

    fn handle_escape(&mut self, kind: KeyEventKind) -> HookOutcome {
        if !self.app_switch_active {
            return HookOutcome::pass_through();
        }

        match kind {
            KeyEventKind::Down => {
                self.app_switch_active = false;
                HookOutcome {
                    suppress: true,
                    ops: vec![SyntheticOp::TapMenuMaskKey],
                    app_switch: AppSwitchAction::Cancel,
                }
            }
            KeyEventKind::Up => HookOutcome::suppress_only(),
        }
    }

    fn handle_alt_event(&mut self, left: bool, right: bool, kind: KeyEventKind) -> HookOutcome {
        match kind {
            KeyEventKind::Down => {
                if left {
                    self.left_alt_down = true;
                }
                if right {
                    self.right_alt_down = true;
                }
                HookOutcome::pass_through()
            }
            KeyEventKind::Up => {
                if left {
                    self.left_alt_down = false;
                }
                if right {
                    self.right_alt_down = false;
                }
                if !self.is_physical_alt_down() {
                    if self.app_switch_active {
                        self.app_switch_active = false;
                        return HookOutcome {
                            suppress: false,
                            ops: vec![SyntheticOp::TapMenuMaskKey],
                            app_switch: AppSwitchAction::Commit,
                        };
                    }
                    if self.ctrl_held_down {
                        return HookOutcome {
                            suppress: false,
                            ops: self.release_ctrl_ops(),
                            app_switch: AppSwitchAction::None,
                        };
                    }
                }
                HookOutcome::pass_through()
            }
        }
    }

    fn handle_shift_event(&mut self, left: bool, right: bool, kind: KeyEventKind) -> HookOutcome {
        let down = kind == KeyEventKind::Down;
        if left {
            self.left_shift_down = down;
        }
        if right {
            self.right_shift_down = down;
        }
        HookOutcome::pass_through()
    }

    fn hold_ctrl_and_tab_ops(&mut self) -> Vec<SyntheticOp> {
        let mut ops = Vec::with_capacity(8);
        if !self.ctrl_held_down {
            ops.push(SyntheticOp::ReleaseAlt);
            ops.push(SyntheticOp::TapMenuMaskKey);
            ops.push(SyntheticOp::HoldCtrl);
            self.ctrl_held_down = true;
        }
        if self.is_physical_shift_down() {
            // Release physical Shift around PageUp so Firefox does not trigger Ctrl+Shift+PageUp tab move.
            if self.left_shift_down {
                ops.push(SyntheticOp::ReleaseLeftShift);
            }
            if self.right_shift_down {
                ops.push(SyntheticOp::ReleaseRightShift);
            }
            ops.push(SyntheticOp::TapPrevTab);
            if self.left_shift_down {
                ops.push(SyntheticOp::PressLeftShift);
            }
            if self.right_shift_down {
                ops.push(SyntheticOp::PressRightShift);
            }
        } else {
            ops.push(SyntheticOp::TapNextTab);
        }
        ops
    }

    fn release_ctrl_ops(&mut self) -> Vec<SyntheticOp> {
        if !self.ctrl_held_down {
            return Vec::new();
        }
        self.ctrl_held_down = false;
        vec![SyntheticOp::ReleaseCtrl, SyntheticOp::TapMenuMaskKey]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_and_multi_tab_cycle_holds_ctrl_until_alt_released() {
        let mut sm = KeyboardStateMachine::new(true);

        assert_eq!(
            sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Down, false, true),
            HookOutcome::pass_through()
        );
        assert!(sm.is_physical_alt_down());

        let first = sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, true);
        assert!(first.suppress);
        assert_eq!(
            first.ops,
            vec![
                SyntheticOp::ReleaseAlt,
                SyntheticOp::TapMenuMaskKey,
                SyntheticOp::HoldCtrl,
                SyntheticOp::TapNextTab,
            ]
        );
        assert_eq!(first.app_switch, AppSwitchAction::None);
        assert!(sm.is_ctrl_held_down());

        assert_eq!(
            sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Up, true, true),
            HookOutcome::suppress_only()
        );

        for _ in 0..3 {
            let next = sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, false, true);
            assert!(next.suppress);
            assert_eq!(next.ops, vec![SyntheticOp::TapNextTab]);
            assert_eq!(
                sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Up, false, true),
                HookOutcome::suppress_only()
            );
        }

        // Alt+Shift+Tab releases Shift around PageUp to switch backward without reordering tabs.
        sm.on_key_event(PhysicalKey::LeftShift, KeyEventKind::Down, false, true);
        let prev = sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, false, true);
        assert!(prev.suppress);
        assert_eq!(
            prev.ops,
            vec![
                SyntheticOp::ReleaseLeftShift,
                SyntheticOp::TapPrevTab,
                SyntheticOp::PressLeftShift,
            ]
        );
        sm.on_key_event(PhysicalKey::LeftShift, KeyEventKind::Up, false, true);

        let rel = sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Up, false, true);
        assert!(!rel.suppress);
        assert_eq!(
            rel.ops,
            vec![SyntheticOp::ReleaseCtrl, SyntheticOp::TapMenuMaskKey]
        );
        assert!(!sm.is_ctrl_held_down());
        assert!(!sm.is_physical_alt_down());
    }

    #[test]
    fn non_browser_foreground_passes_alt_tab_and_alt_backtick_through() {
        let mut sm = KeyboardStateMachine::new(true);
        sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Down, false, false);

        assert_eq!(
            sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, false),
            HookOutcome::pass_through()
        );
        assert_eq!(
            sm.on_key_event(PhysicalKey::Backtick, KeyEventKind::Down, true, false),
            HookOutcome::pass_through()
        );
        assert!(!sm.is_ctrl_held_down());
        assert!(!sm.is_app_switch_active());
    }

    #[test]
    fn alt_backtick_in_browser_steps_and_commits_app_switcher() {
        let mut sm = KeyboardStateMachine::new(true);
        sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Down, false, true);

        let step1 = sm.on_key_event(PhysicalKey::Backtick, KeyEventKind::Down, true, true);
        assert!(step1.suppress);
        assert!(step1.ops.is_empty());
        assert_eq!(step1.app_switch, AppSwitchAction::Step { reverse: false });
        assert!(sm.is_app_switch_active());

        assert_eq!(
            sm.on_key_event(PhysicalKey::Backtick, KeyEventKind::Up, true, true),
            HookOutcome::suppress_only()
        );

        // Shift + Backtick steps backward; Tab while switcher active also steps.
        sm.on_key_event(PhysicalKey::LeftShift, KeyEventKind::Down, true, true);
        let step_back = sm.on_key_event(PhysicalKey::Backtick, KeyEventKind::Down, true, true);
        assert_eq!(
            step_back.app_switch,
            AppSwitchAction::Step { reverse: true }
        );

        sm.on_key_event(PhysicalKey::LeftShift, KeyEventKind::Up, true, true);
        let step_tab = sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, true);
        assert!(step_tab.suppress);
        assert_eq!(
            step_tab.app_switch,
            AppSwitchAction::Step { reverse: false }
        );

        let commit = sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Up, false, true);
        assert!(!commit.suppress);
        assert_eq!(commit.ops, vec![SyntheticOp::TapMenuMaskKey]);
        assert_eq!(commit.app_switch, AppSwitchAction::Commit);
        assert!(!sm.is_app_switch_active());
    }

    #[test]
    fn alt_backtick_mid_tab_cycle_releases_ctrl_then_starts_app_switcher() {
        let mut sm = KeyboardStateMachine::new(true);
        sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Down, false, true);
        sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, true);
        assert!(sm.is_ctrl_held_down());

        let switch = sm.on_key_event(PhysicalKey::Backtick, KeyEventKind::Down, false, true);
        assert!(switch.suppress);
        assert_eq!(
            switch.ops,
            vec![SyntheticOp::ReleaseCtrl, SyntheticOp::TapMenuMaskKey]
        );
        assert_eq!(switch.app_switch, AppSwitchAction::Step { reverse: false });
        assert!(!sm.is_ctrl_held_down());
        assert!(sm.is_app_switch_active());
    }

    #[test]
    fn escape_cancels_active_app_switcher() {
        let mut sm = KeyboardStateMachine::new(true);
        sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Down, false, true);
        sm.on_key_event(PhysicalKey::Backtick, KeyEventKind::Down, true, true);

        let esc = sm.on_key_event(PhysicalKey::Escape, KeyEventKind::Down, true, true);
        assert!(esc.suppress);
        assert_eq!(esc.ops, vec![SyntheticOp::TapMenuMaskKey]);
        assert_eq!(esc.app_switch, AppSwitchAction::Cancel);
        assert!(!sm.is_app_switch_active());

        let alt_up = sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Up, false, true);
        assert_eq!(alt_up.app_switch, AppSwitchAction::None);
    }

    #[test]
    fn llkhf_altdown_bootstraps_missed_alt_down_event() {
        let mut sm = KeyboardStateMachine::new(true);

        let decision = sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, true);
        assert!(decision.suppress);
        assert!(sm.is_physical_alt_down());
        assert!(sm.is_ctrl_held_down());
    }

    #[test]
    fn focus_loss_mid_cycle_releases_ctrl() {
        let mut sm = KeyboardStateMachine::new(true);
        sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Down, false, true);
        sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, true);
        assert!(sm.is_ctrl_held_down());

        let ops = sm.on_focus_changed(false);
        assert_eq!(
            ops,
            vec![SyntheticOp::ReleaseCtrl, SyntheticOp::TapMenuMaskKey]
        );
        assert!(!sm.is_ctrl_held_down());
        assert_eq!(sm.on_watchdog(false), (Vec::new(), AppSwitchAction::None));
    }

    #[test]
    fn watchdog_releases_ctrl_when_alt_is_no_longer_down() {
        let mut sm = KeyboardStateMachine::new(true);
        sm.on_key_event(PhysicalKey::RightAlt, KeyEventKind::Down, false, true);
        sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, true);

        assert_eq!(sm.on_watchdog(true), (Vec::new(), AppSwitchAction::None));
        assert_eq!(
            sm.on_watchdog(false),
            (
                vec![SyntheticOp::ReleaseCtrl, SyntheticOp::TapMenuMaskKey],
                AppSwitchAction::None
            )
        );
        assert!(!sm.is_ctrl_held_down());
    }

    #[test]
    fn left_and_right_alt_only_release_ctrl_when_both_released() {
        let mut sm = KeyboardStateMachine::new(true);
        sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Down, false, true);
        sm.on_key_event(PhysicalKey::RightAlt, KeyEventKind::Down, false, true);
        sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, true);

        assert_eq!(
            sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Up, false, true),
            HookOutcome::pass_through()
        );
        assert!(sm.is_ctrl_held_down());

        let rel = sm.on_key_event(PhysicalKey::RightAlt, KeyEventKind::Up, false, true);
        assert!(!rel.suppress);
        assert_eq!(
            rel.ops,
            vec![SyntheticOp::ReleaseCtrl, SyntheticOp::TapMenuMaskKey]
        );
        assert!(!sm.is_ctrl_held_down());
    }

    #[test]
    fn disabling_or_shutting_down_releases_held_ctrl_and_cancels_switcher() {
        let mut sm = KeyboardStateMachine::new(true);
        sm.on_key_event(PhysicalKey::LeftAlt, KeyEventKind::Down, false, true);
        sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, true);

        let (ops, action) = sm.set_enabled(false);
        assert_eq!(
            ops,
            vec![SyntheticOp::ReleaseCtrl, SyntheticOp::TapMenuMaskKey]
        );
        assert_eq!(action, AppSwitchAction::None);
        assert!(!sm.is_ctrl_held_down());
        assert_eq!(
            sm.on_key_event(PhysicalKey::Tab, KeyEventKind::Down, true, true),
            HookOutcome::pass_through()
        );

        sm.set_enabled(true);
        sm.on_key_event(PhysicalKey::Backtick, KeyEventKind::Down, true, true);
        let (ops2, action2) = sm.force_release();
        assert!(ops2.is_empty());
        assert_eq!(action2, AppSwitchAction::Cancel);
        assert!(!sm.is_app_switch_active());
    }
}
