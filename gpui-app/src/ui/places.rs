//! Places page: Roblox search and the saved place library.
use super::{
    pages::{empty, heading, page},
    *,
};
use crate::state::Game;

#[derive(Default)]
pub(super) struct PlaceSearch {
    query: String,
    results: Vec<Game>,
    cursor: String,
    session: String,
    searched: bool,
}

fn text_field(value: &Value, key: &str) -> String {
    value[key].as_str().unwrap_or_default().to_owned()
}

impl Dashboard {
    fn search_places(&mut self, more: bool, cx: &mut Context<Self>) {
        let query = if more {
            self.places.query.clone()
        } else {
            self.inputs.place_query.read(cx).value().trim().to_owned()
        };
        if query.is_empty() {
            return self.say("Type the name of an experience first.", cx);
        }
        let (cursor, session) = if more {
            (self.places.cursor.clone(), self.places.session.clone())
        } else {
            (String::new(), String::new())
        };
        let payload = json!({ "query": query, "cursor": cursor, "session": session });
        self.request("searchPlaces", payload, cx, move |this, result, cx| {
            let value = match result {
                Ok(value) => value,
                Err(message) => return this.say(message, cx),
            };
            let games: Vec<Game> =
                serde_json::from_value(value["games"].clone()).unwrap_or_default();
            if !more {
                this.places.results.clear();
            }
            for game in games {
                let known = this
                    .places
                    .results
                    .iter()
                    .any(|g| g.place_id == game.place_id);
                if !known {
                    this.places.results.push(game);
                }
            }
            this.places.query = query;
            this.places.cursor = text_field(&value, "nextPageToken");
            this.places.session = text_field(&value, "sessionId");
            this.places.searched = true;
        });
    }

    /// Puts a place (and optionally one of its servers) into the launch form.
    pub(super) fn use_place(
        &mut self,
        place: i64,
        job: &str,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        set_text(&self.inputs.place, place.to_string(), w, cx);
        set_text(&self.inputs.job, job.to_owned(), w, cx);
        self.launch_mode = 0;
        self.modal = None;
        self.go(Page::Accounts, cx);
    }

    fn card_buttons(&self, game: &Game, browsing: bool, cx: &mut Context<Self>) -> Div {
        let place = game.place_id;
        let id = |name: &'static str| (name, place as usize);
        // A saved place can also be in the results, and each card needs its own ID.
        let use_id = if browsing { "use-found" } else { "use-saved" };
        let use_it = button(
            id(use_id),
            "Use place",
            Some("play"),
            Tone::Primary(self.accent()),
        )
        .on_click(cx.listener(move |this, _, w, cx| this.use_place(place, "", w, cx)));
        let bar = row().gap(px(6.)).child(use_it);
        if browsing {
            let saved = self.data.games.iter().any(|g| g.place_id == place);
            let label = if saved { "Saved" } else { "Save" };
            return bar.child(
                button(id("save-place"), label, Some("plus"), Tone::Plain)
                    .when(saved, |el| el.opacity(0.5))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !saved {
                            this.place_action("addGame", place, cx)
                        }
                    })),
            );
        }
        let star = if game.favorite { "★" } else { "☆" };
        bar.child(
            button(id("servers"), "Servers", Some("globe"), Tone::Plain)
                .on_click(cx.listener(move |this, _, _, cx| this.open_servers(place, cx))),
        )
        .child(
            icon_button(id("favorite"), text(star, 16., MUTED)).on_click(
                cx.listener(move |this, _, _, cx| this.place_action("favorite", place, cx)),
            ),
        )
        .child(
            icon_button(id("remove-place"), icon("close", 14., MUTED)).on_click(
                cx.listener(move |this, _, _, cx| this.place_action("removeGame", place, cx)),
            ),
        )
    }

    fn card(&self, game: &Game, browsing: bool, cx: &mut Context<Self>) -> Div {
        let creator = if game.creator.is_empty() {
            "Roblox creator"
        } else {
            &game.creator
        };
        let by = if browsing {
            format!("By {creator} · {} playing", game.players)
        } else {
            format!("By {creator}")
        };
        col()
            .w(px(330.))
            .p(px(12.))
            .gap(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(SURFACE))
            .child(icon("game", 26., SUBTLE))
            .child(strong(game.name.clone(), 13., INK).truncate())
            .child(text(by, 12., MUTED).truncate())
            .child(self.card_buttons(game, browsing, cx))
    }

    fn grid(&self, games: &[Game], browsing: bool, cx: &mut Context<Self>) -> Div {
        let cards: Vec<Div> = games.iter().map(|g| self.card(g, browsing, cx)).collect();
        row()
            .mt(px(14.))
            .flex_wrap()
            .items_stretch()
            .gap(px(12.))
            .children(cards)
    }

    fn search_hint(&self) -> Option<&'static str> {
        if !self.places.searched {
            Some("Search by name. Orbit fills in the place ID for you.")
        } else if self.places.results.is_empty() {
            Some("No places found. Try a different name.")
        } else {
            None
        }
    }

    fn browse_places(&self, cx: &mut Context<Self>) -> Div {
        let tone = Tone::Primary(self.accent());
        let search = button("search-places", "Search", Some("search"), tone)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.search_places(false, cx)));
        let bar = row()
            .mt(px(13.))
            .gap(px(8.))
            .child(icon("search", 14., SUBTLE))
            .child(input(&self.inputs.place_query, 30.).w(px(320.)))
            .child(div().flex_1())
            .child(search);
        let more = button("more-places", "More results", None, Tone::Plain)
            .on_click(cx.listener(|this, _, _, cx| this.search_places(true, cx)));
        col()
            .px(px(18.))
            .py(px(32.))
            .child(strong("Browse Roblox", 14., INK))
            .child(bar)
            .children(
                self.search_hint()
                    .map(|hint| text(hint, 12., MUTED).mt(px(18.))),
            )
            .child(self.grid(&self.places.results, true, cx))
            .when(!self.places.cursor.is_empty(), |el| {
                el.child(row().mt(px(12.)).child(more))
            })
    }

    pub(super) fn places_page(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let add = button("add-place", "Add by ID", Some("plus"), Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, w, cx| this.open_add_place(w, cx)));
        let top = heading(
            "YOUR WORKSPACE",
            "Places",
            "Find an experience by name, then choose it for your accounts.",
        );
        let library = if self.data.games.is_empty() {
            empty(
                "game",
                "No saved places yet",
                "Search above and save an experience for next time.",
            )
        } else {
            self.grid(&self.data.games, false, cx)
        };
        page("places")
            .child(row().child(top).child(add))
            .child(self.browse_places(cx))
            .child(strong("Your saved places", 14., INK).mt(px(20.)))
            .child(library)
    }
}
