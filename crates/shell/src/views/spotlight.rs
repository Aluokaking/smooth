// SPDX-License-Identifier: GPL-3.0-only
// Modified in this fork on 2026-12-30 to add centred Spotlight,
// expandable search results and separate clipboard, settings and power buttons.

//! Spotlight. The field and the results share one top-anchored lens. The three
//! shortcuts have separate lenses so the gaps remain transparent and click-through.
use crate::state::*;
use crate::ui::*;
use smooth_core::color::Color;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

pub const HEIGHT: f32 = 56.0;
const GAP: f32 = 11.0;
pub const BUTTONS_WIDTH: f32 = (HEIGHT + GAP) * SpotButton::ALL.len() as f32;
const ROW: f32 = 50.0;
const PAD: f32 = 9.0;
const CHROME: f32 = HEIGHT + 2.0 * PAD;
const MARGIN: f32 = 12.0;
const FONT: f32 = 20.0;

pub fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

/// Keep the field still as results arrive, leaving room for at least one row.
pub fn top(height: f32, preferred: f32) -> f32 {
    preferred.clamp(0.0, (height - MARGIN - CHROME - ROW).max(0.0))
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    size_at(st, ctx, top(ctx.h, ctx.h * 0.40))
}

pub fn size_at(st: &State, ctx: Ctx, y: f32) -> (f32, f32) {
    let width = ctx.w - 2.0 * MARGIN;
    if !searching(st) {
        return (460.0_f32.min(width - BUTTONS_WIDTH).max(HEIGHT), HEIGHT);
    }
    let room = ctx.h - y - MARGIN;
    let rows = ((room - CHROME) / ROW).floor().clamp(1.0, 7.0);
    let height = CHROME + ROW * (st.results.len() as f32).clamp(1.0, rows);
    (610.0_f32.min(width), height.min(room.max(HEIGHT)))
}

pub fn button_rect(field: Rect, b: SpotButton) -> Rect {
    rect(field.right() + GAP + b as usize as f32 * (HEIGHT + GAP), field.y, HEIGHT, HEIGHT)
}

pub fn button(b: SpotButton) -> (char, &'static str, Act) {
    match b {
        SpotButton::Clipboard => (g::STASH, tr("Clipboard"), Act::Open(What::Clips)),
        SpotButton::Settings => (g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General))),
        SpotButton::Power => (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::SpotPower))),
    }
}

pub fn draw_button(ui: &mut Ui, b: SpotButton) {
    let (glyph, label, act) = button(b);
    let r = ui.p.area();
    ui.p.icon(glyph, r, 22.0, ui.c.text.alpha(if ui.c.dark { 0.82 } else { 0.94 }));
    ui.spot(r, label, HEIGHT * 0.5, act).tip = Some(label.into());
}

fn picture(ui: &Ui, icon: &IconRef, r: Rect) {
    if let IconRef::App(id) = icon {
        if let Some(b) = ui.st.app_icon(id) {
            // Round the trimmed bitmap's own bounds without cropping a wide icon.
            let fit = (r.w / b.w as f32).min(r.h / b.h as f32);
            let area = r.center(b.w as f32 * fit, b.h as f32 * fit);
            return ui.p.image(&b, area, area.w.min(area.h) * 0.16, 1.0);
        }
    }
    ui.picture(icon, r);
}

fn suggestion(st: &State) -> Option<&str> {
    let t = st.drafts.get(&Field::Search)?;
    let h = st.results.first()?;
    (st.field == Some(Field::Search)
        && st.selected == 0
        && matches!(h.act, Act::Launch(_))
        && !t.composing()
        && t.caret == t.len()
        && t.anchor == t.caret
        && !t.text.trim().is_empty()
        && !h.title.eq_ignore_ascii_case(&t.text))
    .then_some(h.title.as_str())
}

/// Recheck the editor and top result in case they changed since the last paint.
pub fn complete(st: &mut State, shown: Option<&str>) -> bool {
    let Some(title) = shown.filter(|s| suggestion(st) == Some(*s)) else { return false };
    st.drafts.entry(Field::Search).or_default().set(title);
    true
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
    ui.p.icon(g::SEARCH, field.cut_left(23.0), 21.0, c.text.alpha(if c.dark { 0.75 } else { 0.90 }));
    field.cut_left(13.0);
    let expanded = searching(st);
    let top = st.results.first().filter(|_| expanded);
    if let Some(h) = top {
        picture(ui, &h.icon, field.cut_right(32.0).center(30.0, 30.0));
        field.cut_right(12.0);
    }

    // Keep the real editor in charge of the preedit string, selection and IME caret.
    ui.edit(field, Field::Search, "", FONT);
    let editor = st.drafts.get(&Field::Search);
    if editor.is_none_or(|t| t.is_empty() && !t.composing()) {
        ui.text(placeholder, field, FONT, 500, c.text.alpha(if c.dark { 0.69 } else { 0.79 }));
        // Reserve a caret position for the IME even before there is typed text.
        if let Some(caret) = &mut ui.out.caret {
            caret.x -= 4.0;
        }
    }
    if !expanded {
        return;
    }
    let query = st.draft(Field::Search);
    if let Some(title) = suggestion(st) {
        let rest = title.get(..query.len()).filter(|p| p.eq_ignore_ascii_case(query)).map(|_| &title[query.len()..]);
        let hint = match rest {
            Some(s) => format!("{}   Tab", s.trim_start()),
            None => format!("→ {title}   Tab"),
        };
        let offset = ui.p.measure(query, FONT, 400) + 8.0;
        let width = ui.p.measure(&hint, 16.0, 500) + 16.0;
        if width + offset <= field.w {
            let tag = rect(field.x + offset, field.cy() - 15.0, width, 30.0);
            ui.p.fill(tag, 9.0, c.track);
            ui.text(&hint, tag.inset(7.0, 0.0), 16.0, 500, c.text.alpha(0.78));
            ui.out.completion = Some(title.into());
        }
    }
    ui.p.fill(rect(18.0, a.y, a.w - 36.0, 1.0), 0.5, c.text.alpha(if c.dark { 0.15 } else { 0.22 }));
    let body = a.inset(PAD, PAD);
    if st.results.is_empty() {
        ui.center(tr("Nothing found"), body, 14.0, 400, c.dim);
    } else {
        ui.out.body = Some((body, ROW * st.results.len() as f32));
    }
}

pub fn selection(st: &State) -> Color {
    let p = st.pal;
    if p.dark || p.edge.is_some() {
        p.raised
    } else {
        p.text.mix(p.accent, 0.45).alpha(0.14)
    }
}

pub fn selected_row(st: &State, width: f32) -> Option<(Rect, f32)> {
    st.results.get(st.selected)?;
    Some((rect(0.0, st.selected as f32 * ROW + 1.0, width, ROW - 2.0), 13.0))
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    ui.out.ring = selected_row(st, a.w);
    for (i, h) in st.results.iter().enumerate() {
        let q = a.cut_top(ROW).inset(0.0, 1.0);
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
        picture(ui, &h.icon, r.cut_left(32.0).center(32.0, 32.0));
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
        assert!(matches!(button(SpotButton::Power).2, Act::Open(What::Menu(Menu::SpotPower))));
    }

    #[test]
    fn tab_only_accepts_a_visible_current_suggestion() {
        use crate::ui::tests::{screen, state, Easel};
        use smooth_core::edit::TextBox;
        let board = Easel::new();
        let mut st = state();
        st.field = Some(Field::Search);
        for (query, title) in [("wx", "微信"), ("jk", "JKLink-v3.8"), ("微", "微信")] {
            st.apps = vec![smooth_platform::apps::App { name: title.into(), id: "app".into(), ..Default::default() }];
            st.drafts.insert(Field::Search, TextBox::new(query));
            st.results = crate::search::results(&st, query);
            let hint = |st: &State, w| board.draw(st, screen(900.0), (w, 210.0), draw).completion;
            assert_eq!(hint(&st, 166.0), None);
            let shown = hint(&st, 610.0);
            assert_eq!(shown.as_deref(), Some(title));
            assert!(!complete(&mut st, None));
            assert!(!complete(&mut st, Some("old")));
            st.selected = 1;
            assert!(!complete(&mut st, shown.as_deref()));
            st.selected = 0;
            let t = st.drafts.get_mut(&Field::Search).unwrap();
            t.anchor = 0;
            assert!(!complete(&mut st, shown.as_deref()));
            let t = st.drafts.get_mut(&Field::Search).unwrap();
            t.anchor = t.caret;
            t.set_preedit("啊", 1);
            assert!(!complete(&mut st, shown.as_deref()));
            st.drafts.get_mut(&Field::Search).unwrap().end_preedit();
            assert!(complete(&mut st, shown.as_deref()));
            assert_eq!(st.drafts[&Field::Search], TextBox::new(title));
            assert_eq!(hint(&st, 610.0), None);
        }
    }
}
