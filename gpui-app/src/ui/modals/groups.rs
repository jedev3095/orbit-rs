//! Create, rename and delete groups.
use super::*;

impl Dashboard {
    pub(in crate::ui) fn open_new_group(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let name = line_input("", String::new(), w, cx);
        self.show(Kind::NewGroup(name), cx);
    }

    fn open_manage_group(&mut self, group: String, w: &mut Window, cx: &mut Context<Self>) {
        let name = line_input("", group.clone(), w, cx);
        self.show(Kind::ManageGroup(group, name), cx);
    }

    fn create_group(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::NewGroup(name),
            ..
        }) = &self.modal
        else {
            return;
        };
        let payload = json!({ "name": read(name, cx) });
        self.submit("createGroup", payload, "Group created.", cx);
    }

    fn rename_group(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::ManageGroup(old, name),
            ..
        }) = &self.modal
        else {
            return;
        };
        let payload = json!({ "oldName": old, "name": read(name, cx) });
        self.submit("renameGroup", payload, "Group renamed.", cx);
    }

    fn confirm_delete(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::ManageGroup(old, _),
            ..
        }) = &self.modal
        else {
            return;
        };
        let old = old.clone();
        self.show(Kind::DeleteGroup(old), cx);
    }

    fn delete_group(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::DeleteGroup(name),
            ..
        }) = &self.modal
        else {
            return;
        };
        let payload = json!({ "name": name });
        self.submit("deleteGroup", payload, "Group deleted. Accounts kept.", cx);
    }

    fn group_list(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let existing = self.data.group_names().into_iter();
        let rows = existing.enumerate().map(|(i, name)| {
            let target = name.clone();
            let manage = kit::button(("manage", i), "Manage", None, Tone::Plain).on_click(
                cx.listener(move |this, _, w, cx| this.open_manage_group(target.clone(), w, cx)),
            );
            row()
                .justify_between()
                .gap(px(8.))
                .child(text(name, 12., INK).flex_1().min_w_0().truncate())
                .child(manage)
        });
        col()
            .id("group-list")
            .max_h(px(230.))
            .overflow_y_scroll()
            .gap(px(8.))
            .children(rows.collect::<Vec<_>>())
    }

    pub(super) fn new_group_body(&self, name: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        let hint = "Groups can be empty. Set an account’s group in its account options.";
        let save = Tone::Primary(self.accent());
        col()
            .gap(px(14.))
            .child(self.group_list(cx))
            .child(field("Group name", input(name, 34.)))
            .child(text(hint, 12., MUTED))
            .child(self.actions("Create group", save, Self::create_group, cx))
    }

    pub(super) fn manage_body(&self, name: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        let delete = kit::button("delete-group", "Delete group", None, Tone::Danger)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.confirm_delete(cx)));
        let save = Tone::Primary(self.accent());
        let buttons = row().justify_between().child(delete).child(self.actions(
            "Save name",
            save,
            Self::rename_group,
            cx,
        ));
        col()
            .gap(px(14.))
            .child(field("Group name", input(name, 34.)))
            .child(text(
                "Renaming updates every account in this group.",
                12.,
                MUTED,
            ))
            .child(buttons)
    }

    pub(super) fn delete_group_body(&self, name: &str, cx: &mut Context<Self>) -> Div {
        let question =
            format!("Delete {name}? Its accounts will have no group. No accounts will be removed.");
        col()
            .gap(px(14.))
            .child(text(question, 12., INK))
            .child(self.actions("Delete group", Tone::Danger, Self::delete_group, cx))
    }
}
