// SPDX-License-Identifier: GPL-3.0-only
// Modified in this fork on 2026-12-29 to replace the Start grid with centred Spotlight,
// expandable search results and separate clipboard, settings and power buttons.

//! Spotlight. The field and the results share one top-anchored lens. The three
//! shortcuts have separate lenses so the gaps remain transparent and click-through.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

pub const HEIGHT: f32 = 56.0;
const GAP: f32 = 11.0;
pub const BUTTONS_WIDTH: f32 = (HEIGHT + GAP) * StartButton::ALL.len() as f32;
const ROW: f32 = 50.0;
const PAD: f32 = 9.0;
const CHROME: f32 = HEIGHT + 2.0 * PAD;
const MARGIN: f32 = 12.0;
const FONT: f32 = 20.0;

pub fn pinned(st: &State) -> Vec<String> {
    match &st.cfg.bar.start_pins {
        Some(p) => p.clone(),
        None => st.pins().to_vec(),
    }
}

pub fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

/// Keep the field still as results arrive, leaving room for at least one row.
pub fn top(height: f32) -> f32 {
    (height * 0.40).min((height - MARGIN - CHROME - ROW).max(0.0))
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let width = ctx.w - 2.0 * MARGIN;
    if !searching(st) {
        return (460.0_f32.min(width - BUTTONS_WIDTH).max(HEIGHT), HEIGHT);
    }
    let room = ctx.h - top(ctx.h) - MARGIN;
    let rows = ((room - CHROME) / ROW).floor().clamp(1.0, 7.0);
    let height = CHROME + ROW * (st.results.len() as f32).clamp(1.0, rows);
    (610.0_f32.min(width), height.min(room.max(HEIGHT)))
}

pub fn button_rect(field: Rect, b: StartButton) -> Rect {
    rect(field.right() + GAP + b as usize as f32 * (HEIGHT + GAP), field.y, HEIGHT, HEIGHT)
}

pub fn button(b: StartButton) -> (char, &'static str, Act) {
    match b {
        StartButton::Clipboard => (g::STASH, tr("Clipboard"), Act::Open(What::Clips)),
        StartButton::Settings => (g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
        StartButton::Power => (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
    }
}

pub fn draw_button(ui: &mut Ui, b: StartButton) {
    let (glyph, label, act) = button(b);
    let r = ui.p.area();
    ui.p.icon(glyph, r, 22.0, ui.c.text.alpha(0.82));
    ui.spot(r, label, HEIGHT * 0.5, act).tip = Some(label.into());
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let row = a.cut_top(HEIGHT);
    let mut field = row.inset(18.0, 0.0);
    let placeholder = tr("Spotlight Search");
    let s = ui.spot(row, placeholder, HEIGHT * 0.5, Act::Field(Field::Search));
    s.role = Role::Field;
    s.glow = None;
    ui.p.icon(g::SEARCH, field.cut_left(23.0), 21.0, c.text.alpha(0.75));
    field.cut_left(13.0);
    let expanded = searching(st);
    let top = st.results.first().filter(|_| expanded);
    if let Some(h) = top {
        ui.picture(&h.icon, field.cut_right(32.0).center(30.0, 30.0));
        field.cut_right(12.0);
    }

    // Keep the real editor in charge of the preedit string, selection and IME caret.
    ui.edit(field, Field::Search, "", FONT);
    let editor = st.drafts.get(&Field::Search);
    if editor.is_none_or(|t| t.is_empty() && !t.composing()) {
        ui.text(placeholder, field, FONT, 500, c.text.alpha(0.69));
        // Reserve a caret position for the IME even before there is typed text.
        if let Some(caret) = &mut ui.out.caret {
            caret.x -= 4.0;
        }
    }
    if !expanded {
        return;
    }
    let query = st.draft(Field::Search);
    if let Some(h) = top.filter(|h| matches!(h.act, Act::Launch(_)) && st.selected == 0) {
        if editor.is_some_and(|t| !t.composing() && t.caret == t.len() && t.anchor == t.caret) {
            let rest = h.title.get(..query.len()).filter(|p| p.eq_ignore_ascii_case(query)).map_or("", |_| &h.title[query.len()..]);
            let hint = format!("{} — {}", rest.trim_start(), tr("Open"));
            let offset = ui.p.measure(query, FONT, 400) + 5.0;
            let width = ui.p.measure(&hint, FONT, 400) + 9.0;
            if width + offset <= field.w {
                let tag = rect(field.x + offset, field.cy() - 15.0, width, 30.0);
                ui.p.fill(tag, 7.0, c.track);
                ui.text(&hint, tag.inset(3.0, 0.0), FONT, 400, c.dim);
            }
        }
    }
    ui.p.fill(rect(18.0, a.y, a.w - 36.0, 1.0), 0.5, c.text.alpha(0.15));
    let body = a.inset(PAD, PAD);
    if st.results.is_empty() {
        ui.center(tr("Nothing found"), body, 14.0, 400, c.dim);
    } else {
        ui.out.body = Some((body, ROW * st.results.len() as f32));
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for (i, h) in st.results.iter().enumerate() {
        let q = a.cut_top(ROW).inset(0.0, 1.0);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.detail = h.sub.clone();
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        if !ui.p.sees(q) {
            continue;
        }
        let mut r = q.inset(12.0, 0.0);
        ui.picture(&h.icon, r.cut_left(32.0).center(32.0, 32.0));
        r.cut_left(13.0);
        let w = ui.p.measure(h.kind, 12.5, 400) + 5.0;
        ui.right(h.kind, r.cut_right(w), 12.5, 400, c.dim);
        r.cut_right(12.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 15.0, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 4.0, r.w, 22.0), 14.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 25.0, r.w, 18.0), 11.5, 400, c.dim);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn power_button_only_opens_a_menu() {
        assert!(matches!(button(StartButton::Power).2, Act::Open(What::Menu(Menu::Power))));
    }
}
