use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Placement {
    Category,
    Project,
    Before,
    After,
}

impl Placement {
    const ALL: [Self; 4] = [Self::Category, Self::Project, Self::Before, Self::After];

    fn class(self) -> &'static str {
        match self {
            Self::Category => "drop-category",
            Self::Project => "drop-project",
            Self::Before => "drop-before",
            Self::After => "drop-after",
        }
    }
}

impl TaskView {
    pub(super) fn category_target(self: &Rc<Self>, widget: &impl IsA<gtk::Widget>, group: &str) {
        self.attach_drop(widget, json!({"group":group}), &[]);
    }

    fn placement(&self, source: &Value, target: &Value, fraction: f64) -> Option<Placement> {
        if target.get("id").is_none() {
            return Some(Placement::Category);
        }
        if source["id"] == target["id"] {
            return None;
        }
        let manual = self.sort.selected() == 4;
        let project = s(target, "kind") == "project" && s(source, "kind") == "todo";
        let pinned = source["kind"] != target["kind"]
            && s(&self.preferences.borrow(), "projectSort") != "first-due";
        if project && (!manual || pinned || (0.25..=0.75).contains(&fraction)) {
            Some(Placement::Project)
        } else if !manual || pinned {
            Some(Placement::Category)
        } else if fraction < 0.5 {
            Some(Placement::Before)
        } else {
            Some(Placement::After)
        }
    }

    pub(super) fn attach_drop(
        self: &Rc<Self>,
        widget: &impl IsA<gtk::Widget>,
        target: Value,
        following: &[Value],
    ) {
        let drop = gtk::DropTarget::new(String::static_type(), gdk::DragAction::MOVE);
        let weak = Rc::downgrade(self);
        let target = Rc::new(target);
        let resolve = move |drop: &gtk::DropTarget, y: f64| {
            let view = weak.upgrade()?;
            let widget = drop.widget()?;
            let placement = view.placement(
                view.drag_task.borrow().as_ref()?,
                &target,
                y / f64::from(widget.height().max(1)),
            )?;
            Some((view, target.clone(), placement))
        };
        let preview = resolve.clone();
        let hover = move |drop: &gtk::DropTarget, _: f64, y: f64| {
            let Some((view, target, placement)) = preview(drop, y) else {
                return gdk::DragAction::empty();
            };
            let widget = drop.widget().unwrap();
            if widget.has_css_class(placement.class()) && view.drop_hint.is_visible() {
                return gdk::DragAction::MOVE;
            }
            for candidate in Placement::ALL {
                widget.remove_css_class(candidate.class());
            }
            widget.add_css_class(placement.class());
            let title = s(&target, "title");
            let group = s(&target, "group");
            let group = if group == "All" { "Inbox" } else { group };
            let hint = match placement {
                Placement::Before => format!("Place before {title}"),
                Placement::After => format!("Place after {title}"),
                Placement::Project => format!("Add to project · {title}"),
                Placement::Category => format!("Move to category · {group}"),
            };
            view.drop_hint.set_text(&hint);
            view.drop_hint.set_visible(true);
            gdk::DragAction::MOVE
        };
        drop.connect_enter(hover.clone());
        drop.connect_motion(hover);
        let hint = self.drop_hint.downgrade();
        drop.connect_leave(move |drop| {
            if let Some(widget) = drop.widget() {
                for placement in Placement::ALL {
                    widget.remove_css_class(placement.class());
                }
            }
            if let Some(label) = hint.upgrade() {
                label.set_visible(false);
            }
        });
        // Only the dragged row can be skipped when finding the next visible peer.
        let following: Vec<_> = following
            .iter()
            .take(2)
            .map(|row| s(row, "id").to_owned())
            .collect();
        drop.connect_drop(move |drop, value, _, y| {
            let Some((view, target, placement)) = resolve(drop, y) else {
                return false;
            };
            let Some(source) = view.drag_task.borrow().clone() else {
                return false;
            };
            if value.get::<String>().ok().as_deref() != Some(s(&source, "id")) {
                return false;
            }
            let group = s(&target, "group");
            let id = s(&target, "id");
            match placement {
                Placement::Project => view.drop_task(&source, group, "", Some(id)),
                Placement::Category => view.drop_task(&source, group, "", None),
                Placement::Before => view.drop_task(&source, group, id, None),
                Placement::After => {
                    let next = following
                        .iter()
                        .map(String::as_str)
                        .find(|id| *id != s(&source, "id"))
                        .unwrap_or("");
                    view.drop_task(&source, group, next, None);
                }
            }
            true
        });
        widget.add_controller(drop);
    }
}
