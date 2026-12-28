//! View: the Library page: the search and the filters, what's found in tiles, and the question before one is deleted. The
//! tiles scroll on their own, and only the rows in view are drawn.

// ── Imports ───────────────────────────────
use std::rc::Rc;

use broshot_core::catalog::Entry;
use iro_ui::rune::{El, GrowthSpec, TextEdit, Tx, col, el, row};
use iro_ui::style::Look;
use iro_ui::{Button, EmptyState, SelectOption, Size, Spinner, TextField, Variant, icons};

use super::{State, When, delete, read_rest};
use crate::app::{self, App, View};
use crate::parts::room::tiles;
use crate::parts::{fields, tile};
use crate::shell::{Confirm, center, page};
use crate::theme::{px, title, words};
use crate::{format, motion, viewer};

// ── Constants ─────────────────────────────
const TILE: f32 = 220.0;
/// A tile's words, about, for the height of rows not drawn yet.
const WORDS: f32 = 44.0;
/// The filters list this many tags, the most used; the search finds the rest.
const TAGS: usize = 300;
const SORTS: [&str; 2] = ["Newest first", "Oldest first"];
/// Under this width, in points, the search is on a line of its own.
const ONE_LINE: f32 = 940.0;

// ── Private helpers ───────────────────────
/// A filter by an app or a tag; none while there's nothing to pick.
fn filter(
    s: &App,
    look: &Look,
    layer: &mut Vec<El>,
    (key, label, all): (&'static str, &str, &str),
    options: &[(String, usize)],
    set: fn(&mut State) -> &mut Option<String>,
    now: Option<&str>,
) -> Option<El> {
    if options.is_empty() {
        return None;
    }
    let mut list = vec![SelectOption::new("", all)];
    list.extend(options.iter().take(TAGS).map(|(name, many)| SelectOption::new(name, name).hint(many.to_string())));
    if let Some(now) = now.filter(|now| !list.iter().any(|one| one.value == *now)) {
        list.push(SelectOption::new(now, now));
    }
    let select = fields::select(s, key, &list, now.unwrap_or_default(), move |s, picked| {
        *set(&mut s.library) = (!picked.is_empty()).then(|| picked.into());
    });
    Some(select.label(label).width(150.0).build(look, layer))
}

fn toolbar(s: &App, look: &Look, layer: &mut Vec<El>) -> El {
    let gap = px(look, "--iro-space-2");
    let library = &s.library;
    let search = TextField::new("library-search", &library.search)
        .label("Search")
        .placeholder("Search text, objects, tags, apps and dates")
        .start(&icons::SEARCH)
        .on_edit(|s: &mut App| &mut s.library.search)
        // A new `TextEdit` would lose the keyboard.
        .search(|s: &mut App| s.library.search.replace_text(""));
    let search = row().grow(1.0).min_w(0.0).child(search.build(look).w_full());

    let apps = ("library-app", "App", "All apps");
    let apps = filter(s, look, layer, apps, &library.shelf.apps, |state| &mut state.app, library.app.as_deref());
    let tags = ("library-tag", "Tag", "All tags");
    let tags = filter(s, look, layer, tags, &library.shelf.tags, |state| &mut state.tag, library.tag.as_deref());
    let whens = When::ALL.map(|(_, label)| SelectOption::new(label, label));
    let now = When::ALL.iter().find(|(when, _)| *when == library.when).map_or("", |(_, label)| label);
    let when = fields::select(s, "library-when", &whens, now, |s, picked| {
        if let Some((when, _)) = When::ALL.iter().find(|(_, label)| *label == picked) {
            s.library.when = *when;
        }
    });
    let when = when.label("Date").width(130.0).build(look, layer);
    let sorts = SORTS.map(|label| SelectOption::new(label, label));
    let now = SORTS[usize::from(library.oldest_first)];
    let sort = fields::select(s, "library-sort", &sorts, now, |s, picked| s.library.oldest_first = picked == SORTS[1]);
    let sort = sort.label("Order").width(140.0).build(look, layer);

    let filters = [apps, tags, Some(when), Some(sort)].into_iter().flatten();
    let line = || row().w_full().gap(gap).items_center();
    if s.room.under(ONE_LINE) {
        let filters = line().children(filters.map(|one| one.grow(1.0).flex_basis(0.0).min_w(0.0)));
        return col().w_full().gap(gap).child(line().child(search)).child(filters);
    }
    line().child(search).children(filters)
}

/// How many there are, and how far Mirage is with them.
fn standing(s: &App, look: &Look) -> El {
    let library = &s.library;
    let (waiting, unread) = library.left;
    let note = |text: String| words(look, text, "--iro-text-sm", "--iro-fg-3");
    let mut line = row().w_full().h(px(look, "--iro-space-6")).gap(px(look, "--iro-space-3")).items_center();
    let count = note(format::count(library.found.len(), "screenshot"));
    line = line.child(count);
    if s.settings.mirage.on && waiting > 0 {
        let reading = row().gap(px(look, "--iro-space-2")).items_center().child(Spinner::new().build(look));
        line = line.child(reading.child(note(format!("Mirage reads {}", format::count(waiting, "screenshot")))));
    } else if s.settings.mirage.on && unread > 0 {
        let read = Button::new(format!("Read {} more", format::count(unread, "screenshot")));
        let read = read.key("read-rest").size(Size::Sm).variant(Variant::Ghost).icon(&icons::SPARKLES);
        line = line.child(read.on_press(read_rest).build(look));
    }
    line
}

/// A row of the list: tiles from a place on, or the line before those that only nearly match.
#[derive(Clone, Copy)]
enum Line {
    Tiles(usize, usize),
    Close,
}

fn lines(library: &State, columns: usize) -> Vec<Line> {
    let rows = |from: usize, to: usize| {
        (from..to).step_by(columns).map(move |at| Line::Tiles(at, columns.min(to - at))).collect::<Vec<_>>()
    };
    let (exact, all) = (library.exact, library.found.len());
    let mut lines = rows(0, exact);
    if exact < all {
        lines.push(Line::Close);
        lines.extend(rows(exact, all));
    }
    lines
}

fn grid(s: &App, look: &Rc<Look>, gap: f32) -> El {
    let columns = s.room.columns(gap * 2.0, f32::INFINITY, TILE, gap);
    let width = (s.room.width() - gap * (columns + 1) as f32) / columns as f32;
    let lines = Rc::new(lines(&s.library, columns));
    let (look, count) = (look.clone(), lines.len());
    let list = col().w_full().role("list").label("Screenshots").growth(GrowthSpec::default()).key("library-tiles");
    list.virtual_rows(
        count,
        width / 1.6 + WORDS + gap,
        |_: &App, i| format!("line-{i}").into(),
        move |s: &App, i| match lines.get(i) {
            Some(Line::Tiles(from, many)) => {
                let shown = s.library.found().skip(*from).take(*many);
                let tile = |(place, entry): (usize, &Entry)| {
                    let tile = tile::build(s, &look, entry, viewer::open);
                    let tile = if s.library.new_in(place) { motion::arrive(&look, tile) } else { tile };
                    el().min_w(0.0).child(tile.w_full()).key(format!("place-{place}-{}", entry.id))
                };
                let mut cells: Vec<El> = (*from..).zip(shown).map(tile).collect();
                cells.resize_with(columns, el);
                tiles(columns, (gap, gap), cells).pb(gap)
            }
            Some(Line::Close) => {
                let about = words(&*look, "Nearly what you searched for", "--iro-text-sm", "--iro-fg-3");
                col().w_full().pb(gap / 2.0).child(title(&*look, "Close matches")).child(about)
            }
            None => el(),
        },
    )
}

/// Asks before a screenshot goes to the trash.
pub fn question(s: &App, look: &Look, layer: &mut Vec<El>) {
    let Some(entry) = s.library.deleting.and_then(|id| s.library.entry(id)) else { return };
    let question = Confirm {
        key: "delete",
        title: format!("Delete \"{}\"?", tile::name(entry)),
        description: format!("{} goes to the trash.", format::path(&entry.path)),
        confirm: "Delete",
        variant: Variant::Danger,
        busy: false,
    };
    question.build(look, layer, |s: &mut App| s.library.deleting = None, |s: &mut App, tx: &mut Tx| delete(s, tx));
}

// ── Public API ────────────────────────────
pub fn view(s: &App, look: &Rc<Look>, layer: &mut Vec<El>) -> El {
    let gap = px(&**look, "--iro-space-4");
    let library = &s.library;
    let empty = |title: &str| EmptyState::new(title).icon(&icons::IMAGES);
    let main = if let Some(why) = &library.error {
        center(look, empty("Couldn't read the library").text(why.as_str()).build(&**look))
    } else if !library.loaded {
        center(look, Spinner::new().build(&**look))
    } else if library.found.is_empty() && library.narrowed() {
        let clear = Button::new("Show everything").key("show-all").on_press(|s: &mut App| {
            let state = &mut s.library;
            state.search = TextEdit::new("");
            (state.app, state.tag, state.when) = (None, None, When::Any);
        });
        center(look, empty("Nothing matches").action(|c| vec![clear.build(c)]).build(&**look))
    } else if library.found.is_empty() {
        let take = Button::new("Take one").key("take-one").variant(Variant::Primary);
        let take = take.on_press(|s: &mut App| app::show(s, View::Capture));
        center(look, empty("No screenshots yet").action(|c| vec![take.build(c)]).build(&**look))
    } else {
        page::scroller(s, View::Library).child(grid(s, look, gap).px(gap).pt(2.0))
    };
    let head = col().w_full().gap(gap / 4.0).px(gap).pt(px(&**look, "--iro-space-2"));
    let head = head.child(toolbar(s, look, layer)).child(standing(s, look));
    col().w_full().grow(1.0).min_h(0.0).gap(gap / 4.0).child(head).child(main)
}
