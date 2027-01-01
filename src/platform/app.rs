use std::time::{Duration, Instant};

use crate::math::Vec2;
use crate::render::default_slot_rgb;
use crate::species::appearance::{hsv_to_rgb, rgb_to_hsv, ColorSlot};
use crate::species::cat::{CatController, Coat, SCALE_LARGE};
use crate::species::red_panda::RedPandaController;
use crate::species::shark::{SharkController, SharkVariant};
use crate::species::sparrow::{SparrowController, SparrowVariant};
use crate::species::{CompanionSpecies, SoundCue, SpeciesKind};
use crate::ui::{
    hit_test, hsv_t_from_x, slider_scale_from_x, species_style_count, DragMode, PanelState,
    PanelTarget, QUICK_SWATCHES,
};

use super::audio::SoundBank;
use super::config::{save_settings, SavedSettings};

pub(super) const CANVAS_SIZE: u32 = 320;
pub(super) const DOT_SIZE: u32 = 24;

/// Computes a 64-px-aligned offscreen canvas size so even giant scales (up to 1500%) never clip.
pub(super) fn desired_canvas_size(scale: f32) -> u32 {
    let raw = (256.0 * scale.max(1.0)).ceil() as u32;
    let clamped = raw.clamp(CANVAS_SIZE, 2240);
    (clamped + 63) & !63
}

/// Persists current panel/companion settings to local user config (`settings.ini`).
pub(super) fn save_panel_settings(panel: &PanelState) {
    save_settings(&SavedSettings {
        lang: panel.lang,
        species: panel.species,
        coat: panel.coat,
        shark_variant: panel.shark_variant,
        sparrow_variant: panel.sparrow_variant,
        drag_style: panel.drag_style,
        scale: panel.scale,
        show_dot: panel.show_dot,
        sound_enabled: panel.sound_enabled,
        appearance: panel.appearance,
    });
}

/// Authoritative one-way sync from live runtime state into `PanelState`
/// so the floating settings card can NEVER drift out of sync with the active companion.
pub(super) fn sync_panel_state(
    panel: &mut PanelState,
    pet: &ActivePet,
    sound_enabled: bool,
    manual_loading: bool,
) {
    panel.species = pet.active().kind();
    panel.coat = pet.cat.coat;
    panel.shark_variant = pet.shark_variant;
    panel.sparrow_variant = pet.sparrow_variant;
    panel.drag_style = pet.cat.drag_style;
    panel.appearance = pet.cat.appearance;
    if !panel.editing_size {
        panel.scale = pet.active().scale();
    }
    panel.paused = pet.active().paused();
    panel.show_dot = pet.active().show_dot();
    panel.sound_enabled = sound_enabled;
    panel.manual_load = manual_loading;
    panel.show_bones = pet.active().show_bones();
}

enum NonCatSpecies {
    Shark(SharkController),
    RedPanda(RedPandaController),
    Sparrow(SparrowController),
}

/// Shared polymorphic desktop companion container used identically by Windows and macOS loops.
pub(super) struct ActivePet {
    pub cat: CatController,
    other: Option<NonCatSpecies>,
    pub shark_variant: SharkVariant,
    pub sparrow_variant: SparrowVariant,
}

impl ActivePet {
    pub fn new(start_pos: Vec2) -> Self {
        Self {
            cat: CatController::new(start_pos),
            other: None,
            shark_variant: SharkVariant::Classic,
            sparrow_variant: SparrowVariant::TreeSparrow,
        }
    }

    #[inline]
    pub fn active(&self) -> &dyn CompanionSpecies {
        match self.other {
            Some(NonCatSpecies::Shark(ref s)) => s,
            Some(NonCatSpecies::RedPanda(ref r)) => r,
            Some(NonCatSpecies::Sparrow(ref b)) => b,
            None => &self.cat,
        }
    }

    #[inline]
    pub fn active_mut(&mut self) -> &mut dyn CompanionSpecies {
        match self.other {
            Some(NonCatSpecies::Shark(ref mut s)) => s,
            Some(NonCatSpecies::RedPanda(ref mut r)) => r,
            Some(NonCatSpecies::Sparrow(ref mut b)) => b,
            None => &mut self.cat,
        }
    }

    pub fn set_shark_variant(&mut self, variant: SharkVariant) {
        self.shark_variant = variant;
        if let Some(NonCatSpecies::Shark(ref mut s)) = self.other {
            s.set_variant(variant);
        }
    }

    pub fn set_sparrow_variant(&mut self, variant: SparrowVariant) {
        self.sparrow_variant = variant;
        if let Some(NonCatSpecies::Sparrow(ref mut b)) = self.other {
            b.set_variant(variant);
        }
    }

    pub fn switch_to(&mut self, kind: SpeciesKind, cursor: Vec2, manual_loading: bool) {
        if self.active().kind() == kind {
            return;
        }
        let scale = self.active().scale();
        let paused = self.active().paused();
        let show_dot = self.active().show_dot();
        let show_bones = self.active().show_bones();

        match kind {
            SpeciesKind::Cat => {
                self.other = None;
                self.cat.pos = cursor.add(Vec2::new(-54.0, -16.0));
                self.cat.vel = Vec2::default();
                self.cat.cursor = cursor;
                self.cat.scale = scale;
                self.cat.paused = paused;
                self.cat.show_dot = show_dot;
                self.cat.show_bones = show_bones;
                self.cat.set_system_loading(manual_loading);
                self.cat.on_mouse_move(cursor);
            }
            SpeciesKind::Shark => {
                let mut s = SharkController::new(cursor);
                s.set_variant(self.shark_variant);
                s.set_scale(scale);
                s.set_paused(paused);
                s.set_show_dot(show_dot);
                s.set_show_bones(show_bones);
                s.set_system_loading(manual_loading);
                s.on_mouse_move(cursor);
                self.other = Some(NonCatSpecies::Shark(s));
            }
            SpeciesKind::RedPanda => {
                let mut r = RedPandaController::new(cursor);
                r.set_scale(scale);
                r.set_paused(paused);
                r.set_show_dot(show_dot);
                r.set_show_bones(show_bones);
                r.set_system_loading(manual_loading);
                r.on_mouse_move(cursor);
                self.other = Some(NonCatSpecies::RedPanda(r));
            }
            SpeciesKind::Sparrow => {
                let mut b = SparrowController::new(cursor);
                b.set_variant(self.sparrow_variant);
                b.set_scale(scale);
                b.set_paused(paused);
                b.set_show_dot(show_dot);
                b.set_show_bones(show_bones);
                b.set_system_loading(manual_loading);
                b.on_mouse_move(cursor);
                self.other = Some(NonCatSpecies::Sparrow(b));
            }
        }
    }
}

/// Platform-agnostic side effects returned by shared panel event handlers.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct PanelEffects {
    pub panel_dirty: bool,
    pub appearance_changed: bool,
    pub dot_visibility_changed: bool,
    pub lang_changed: bool,
    pub start_window_drag: bool,
    pub close_panel: bool,
    pub toggle_pause: bool,
    pub quit: bool,
}

fn apply_coat_selection(
    pet: &mut ActivePet,
    panel: &mut PanelState,
    coat: Coat,
    cursor: Vec2,
    sound_enabled: bool,
    manual_loading: bool,
) {
    if pet.cat.coat != coat {
        pet.cat.appearance.colors.fur = None;
        pet.cat.appearance.colors.stripe = None;
        pet.cat.appearance.colors.bib = None;
    }
    pet.cat.coat = coat;
    pet.switch_to(SpeciesKind::Cat, cursor, manual_loading);
    panel.radial_species = None;
    sync_panel_state(panel, pet, sound_enabled, manual_loading);
    panel.sync_hsv_from_active();
    save_panel_settings(panel);
}

const FEEDBACK_FORM_URL: &str =
    "https://docs.google.com/forms/d/e/1FAIpQLSdPlhnp1U6Bp3b0U8H_PR0P6GiR3KRGnDFbpUtwgbfQ4J6IoQ/viewform";

fn open_external_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

/// Shared handler for pointer-down inside the floating settings panel (Windows & macOS).
#[allow(clippy::too_many_arguments)]
pub(super) fn handle_panel_down(
    lx: f32,
    ly: f32,
    cursor: Vec2,
    panel: &mut PanelState,
    pet: &mut ActivePet,
    sound_bank: &mut SoundBank,
    manual_loading: &mut bool,
) -> PanelEffects {
    let mut fx = PanelEffects::default();
    let target = hit_test(
        lx,
        ly,
        panel.tab,
        panel.species,
        panel.lang_menu_open,
        panel.radial_species,
    );
    panel.hover = target;

    if panel.editing_size && target != PanelTarget::SizeInput {
        if let Some(new_scale) = panel.commit_size_edit() {
            pet.active_mut().set_scale(new_scale);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
        }
        fx.panel_dirty = true;
    }

    match target {
        PanelTarget::HeaderDrag => {
            panel.drag = DragMode::MovePanel;
            fx.start_window_drag = true;
            fx.panel_dirty = true;
        }
        PanelTarget::FeedbackBtn => {
            open_external_url(FEEDBACK_FORM_URL);
            fx.panel_dirty = true;
        }
        PanelTarget::LangBtn => {
            panel.lang_menu_open = !panel.lang_menu_open;
            fx.panel_dirty = true;
        }
        PanelTarget::LangOption(lang) => {
            panel.lang = lang;
            panel.lang_menu_open = false;
            save_panel_settings(panel);
            fx.lang_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::Tab(t) => {
            panel.tab = t;
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            panel.sync_hsv_from_active();
            fx.panel_dirty = true;
        }
        PanelTarget::OutsideCard => {
            fx.close_panel = true;
        }
        PanelTarget::RadialHub | PanelTarget::RadialDismiss => {
            panel.radial_species = None;
            panel.hover = PanelTarget::None;
            fx.panel_dirty = true;
        }
        PanelTarget::Species(sp) => {
            pet.switch_to(sp, cursor, *manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            if species_style_count(sp) > 1 {
                panel.radial_species = Some(sp);
                panel.radial_anim = 0.0;
                panel.drag = DragMode::Radial;
                panel.hover = PanelTarget::RadialHub;
            } else {
                panel.radial_species = None;
            }
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::Coat(c) => {
            apply_coat_selection(pet, panel, c, cursor, sound_bank.enabled, *manual_loading);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::SharkVariantBtn(sv) => {
            pet.set_shark_variant(sv);
            pet.switch_to(SpeciesKind::Shark, cursor, *manual_loading);
            panel.radial_species = None;
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::SparrowVariantBtn(bv) => {
            pet.set_sparrow_variant(bv);
            pet.switch_to(SpeciesKind::Sparrow, cursor, *manual_loading);
            panel.radial_species = None;
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::SizeInput => {
            panel.start_size_edit();
            fx.panel_dirty = true;
        }
        PanelTarget::SizeReset => {
            let was_editing = panel.editing_size;
            panel.cancel_size_edit();
            if was_editing || (pet.active().scale() - SCALE_LARGE).abs() >= 0.025 {
                pet.active_mut().set_scale(SCALE_LARGE);
                sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
                save_panel_settings(panel);
                fx.panel_dirty = true;
            }
        }
        PanelTarget::SizeSlider => {
            panel.drag = DragMode::Size;
            let new_scale = slider_scale_from_x(lx);
            pet.active_mut().set_scale(new_scale);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            fx.panel_dirty = true;
        }
        PanelTarget::DragStyleBtn(ds) => {
            pet.cat.drag_style = ds;
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.panel_dirty = true;
        }
        PanelTarget::ToggleDot => {
            let next_dot = !pet.active().show_dot();
            pet.active_mut().set_show_dot(next_dot);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.dot_visibility_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::ToggleSound => {
            sound_bank.enabled = !sound_bank.enabled;
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            if sound_bank.enabled {
                let preview_cue = match pet.active().kind() {
                    SpeciesKind::Cat => SoundCue::Meow,
                    SpeciesKind::Sparrow => SoundCue::BirdChirp(pet.sparrow_variant),
                    SpeciesKind::RedPanda => SoundCue::Chirp,
                    SpeciesKind::Shark => SoundCue::PawTap,
                };
                sound_bank.play(preview_cue);
            } else {
                sound_bank.stop();
            }
            save_panel_settings(panel);
            fx.panel_dirty = true;
        }
        PanelTarget::ToggleLoad => {
            *manual_loading = !*manual_loading;
            pet.active_mut().set_system_loading(*manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            fx.panel_dirty = true;
        }
        PanelTarget::ToggleBones => {
            let next_bones = !pet.active().show_bones();
            pet.active_mut().set_show_bones(next_bones);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            fx.panel_dirty = true;
        }
        PanelTarget::SyncEyesBtn => {
            let src_rgb = match panel.active_slot {
                ColorSlot::EyeR => pet
                    .cat
                    .appearance
                    .colors
                    .eye_r
                    .unwrap_or_else(|| default_slot_rgb(pet.cat.coat, ColorSlot::EyeR)),
                _ => pet
                    .cat
                    .appearance
                    .colors
                    .eye_l
                    .or(pet.cat.appearance.colors.eye_r)
                    .unwrap_or_else(|| default_slot_rgb(pet.cat.coat, ColorSlot::EyeL)),
            };
            pet.cat.appearance.colors.eye_l = Some(src_rgb);
            pet.cat.appearance.colors.eye_r = Some(src_rgb);
            pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            panel.sync_hsv_from_active();
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::ToggleSticker => {
            pet.cat.appearance.sticker_border = !pet.cat.appearance.sticker_border;
            pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::ToggleVelvet => {
            pet.cat.appearance.velvet_shading = !pet.cat.appearance.velvet_shading;
            pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::ToggleFelt => {
            pet.cat.appearance.wool_felt = !pet.cat.appearance.wool_felt;
            pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::EyeShapeBtn(sh) => {
            pet.cat.appearance.eye_style.shape = sh;
            pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::EyeFillBtn(fl) => {
            pet.cat.appearance.eye_style.fill = fl;
            pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::ColorSlotBtn(slot) => {
            panel.active_slot = slot;
            panel.sync_hsv_from_active();
            fx.panel_dirty = true;
        }
        PanelTarget::Swatch(idx) => {
            if let Some(&rgb) = QUICK_SWATCHES.get(idx) {
                pet.cat.appearance.colors.set(panel.active_slot, Some(rgb));
                pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
                sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
                panel.hsv = rgb_to_hsv(rgb);
                save_panel_settings(panel);
                fx.appearance_changed = true;
                fx.panel_dirty = true;
            }
        }
        PanelTarget::HueSlider | PanelTarget::SatSlider | PanelTarget::ValSlider => {
            panel.drag = match target {
                PanelTarget::HueSlider => {
                    panel.hsv.0 = hsv_t_from_x(lx) * 360.0;
                    DragMode::Hue
                }
                PanelTarget::SatSlider => {
                    panel.hsv.1 = hsv_t_from_x(lx);
                    DragMode::Sat
                }
                _ => {
                    panel.hsv.2 = hsv_t_from_x(lx);
                    DragMode::Val
                }
            };
            let rgb = hsv_to_rgb(panel.hsv.0, panel.hsv.1, panel.hsv.2);
            pet.cat.appearance.colors.set(panel.active_slot, Some(rgb));
            pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::SavePresetBtn => {
            pet.cat.appearance.save_current_as_preset();
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            save_panel_settings(panel);
            fx.panel_dirty = true;
        }
        PanelTarget::ApplyPresetBtn => {
            if pet.cat.appearance.apply_saved_preset() {
                pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
                sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
                panel.sync_hsv_from_active();
                save_panel_settings(panel);
                fx.appearance_changed = true;
                fx.panel_dirty = true;
            }
        }
        PanelTarget::ResetColorsBtn => {
            pet.cat.appearance.reset_colors();
            pet.switch_to(SpeciesKind::Cat, cursor, *manual_loading);
            sync_panel_state(panel, pet, sound_bank.enabled, *manual_loading);
            panel.sync_hsv_from_active();
            save_panel_settings(panel);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        PanelTarget::PauseBtn => fx.toggle_pause = true,
        PanelTarget::ExitBtn => fx.quit = true,
        PanelTarget::None => {
            if panel.lang_menu_open {
                panel.lang_menu_open = false;
                fx.panel_dirty = true;
            }
        }
    }

    fx
}

/// Shared handler for pointer-hover / slider-drag inside the panel (excluding native OS window move).
pub(super) fn handle_panel_hover(
    lx: f32,
    ly: f32,
    cursor: Vec2,
    panel: &mut PanelState,
    pet: &mut ActivePet,
    sound_enabled: bool,
    manual_loading: bool,
) -> PanelEffects {
    let mut fx = PanelEffects::default();
    match panel.drag {
        DragMode::MovePanel => {}
        DragMode::Size => {
            let new_scale = slider_scale_from_x(lx);
            if (new_scale - pet.active().scale()).abs() > 0.002 {
                pet.active_mut().set_scale(new_scale);
                sync_panel_state(panel, pet, sound_enabled, manual_loading);
                fx.panel_dirty = true;
            }
        }
        DragMode::Hue | DragMode::Sat | DragMode::Val => {
            match panel.drag {
                DragMode::Hue => panel.hsv.0 = hsv_t_from_x(lx) * 360.0,
                DragMode::Sat => panel.hsv.1 = hsv_t_from_x(lx),
                _ => panel.hsv.2 = hsv_t_from_x(lx),
            }
            let rgb = hsv_to_rgb(panel.hsv.0, panel.hsv.1, panel.hsv.2);
            pet.cat.appearance.colors.set(panel.active_slot, Some(rgb));
            if pet.active().kind() != SpeciesKind::Cat {
                pet.switch_to(SpeciesKind::Cat, cursor, manual_loading);
            }
            sync_panel_state(panel, pet, sound_enabled, manual_loading);
            fx.appearance_changed = true;
            fx.panel_dirty = true;
        }
        DragMode::Radial | DragMode::None => {
            let h = hit_test(
                lx,
                ly,
                panel.tab,
                panel.species,
                panel.lang_menu_open,
                panel.radial_species,
            );
            if h != panel.hover {
                panel.hover = h;
                fx.panel_dirty = true;
            }
        }
    }
    fx
}

/// Shared handler for pointer-up inside the panel (commits slider drags & radial drag-release).
pub(super) fn handle_panel_up(
    cursor: Vec2,
    panel: &mut PanelState,
    pet: &mut ActivePet,
    sound_enabled: bool,
    manual_loading: bool,
) -> PanelEffects {
    let mut fx = PanelEffects::default();
    if panel.drag == DragMode::Radial {
        panel.drag = DragMode::None;
        match panel.hover {
            PanelTarget::Coat(c) => {
                apply_coat_selection(pet, panel, c, cursor, sound_enabled, manual_loading);
                fx.appearance_changed = true;
            }
            PanelTarget::SharkVariantBtn(sv) => {
                pet.set_shark_variant(sv);
                pet.switch_to(SpeciesKind::Shark, cursor, manual_loading);
                panel.radial_species = None;
                sync_panel_state(panel, pet, sound_enabled, manual_loading);
                save_panel_settings(panel);
                fx.appearance_changed = true;
            }
            PanelTarget::SparrowVariantBtn(bv) => {
                pet.set_sparrow_variant(bv);
                pet.switch_to(SpeciesKind::Sparrow, cursor, manual_loading);
                panel.radial_species = None;
                sync_panel_state(panel, pet, sound_enabled, manual_loading);
                save_panel_settings(panel);
                fx.appearance_changed = true;
            }
            PanelTarget::RadialDismiss => {
                panel.radial_species = None;
            }
            _ => {}
        }
        fx.panel_dirty = true;
    } else if panel.drag != DragMode::None {
        let was_move = panel.drag == DragMode::MovePanel;
        panel.drag = DragMode::None;
        if !was_move {
            sync_panel_state(panel, pet, sound_enabled, manual_loading);
            save_panel_settings(panel);
        }
        fx.panel_dirty = true;
    }
    fx
}

/// Tracks the 60-second smooth-sleep window (60 FPS for first 60s -> 50 ms deep-sleep saving).
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SleepPacing {
    sleep_started_at: Option<Instant>,
}

impl SleepPacing {
    pub fn is_deep_sleep(&mut self, is_sleeping: bool, is_paused: bool, now: Instant) -> bool {
        if is_sleeping && !is_paused {
            let started = *self.sleep_started_at.get_or_insert(now);
            now.duration_since(started) >= Duration::from_secs(60)
        } else {
            self.sleep_started_at = None;
            false
        }
    }
}
