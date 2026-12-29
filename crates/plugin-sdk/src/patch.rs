//! A patch replaces one node's properties by child-index path.
//! Reconcile keyed siblings before visiting their new paths. Unkeyed children
//! truncate or append by position. The first frame starts on an empty tree.
use crate::ui::{Kind, Node};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

pub use terust_plugin_protocol::patch::{Patch, Token};

pub fn diff<A: Serialize + PartialEq>(old: Option<&Node<A>>, new: &Node<A>) -> Vec<Patch> {
    let mut patches = Vec::new();
    visit(old, new, &mut Vec::new(), &mut patches);
    patches
}

fn token<A: Serialize>(a: &A) -> Token {
    postcard::to_allocvec(a).expect("invalid plugin action")
}

// Ordered prefixes (including append/truncate) need no map. Incomplete or
// ambiguous identities fall back to the positional protocol for this parent.
fn reorder<A>(old: &Node<A>, new: &Node<A>) -> Option<Vec<Option<usize>>> {
    let key = |node: &Arc<Node<A>>| node.key.as_ref().is_some_and(|s| !s.is_empty());
    if old
        .children
        .iter()
        .zip(&new.children)
        .all(|(a, b)| Arc::ptr_eq(a, b) || a.key == b.key)
        || !old.children.iter().chain(&new.children).all(key)
    {
        return None;
    }
    let mut indices = HashMap::with_capacity(old.children.len());
    for (i, child) in old.children.iter().enumerate() {
        if indices.insert(child.key.as_deref()?, i).is_some() {
            return None;
        }
    }
    let mut seen = HashSet::with_capacity(new.children.len());
    let mut order = Vec::with_capacity(new.children.len());
    for child in &new.children {
        let key = child.key.as_deref()?;
        if !seen.insert(key) {
            return None;
        }
        order.push(indices.get(key).copied());
    }
    Some(order)
}

fn visit<A: Serialize + PartialEq>(
    old: Option<&Node<A>>,
    new: &Node<A>,
    path: &mut Vec<usize>,
    patches: &mut Vec<Patch>,
) {
    let order = old.and_then(|prev| reorder(prev, new));
    let patch_index = patches.len();
    let reordered = order.is_some();
    if reordered
        || old.is_none_or(|o| {
            o.kind != new.kind
                || o.style != new.style
                || o.press != new.press
                || o.context != new.context
                || o.clipboard != new.clipboard
                || o.children.len() != new.children.len()
        })
    {
        let kind = match &new.kind {
            Kind::Row => Kind::Row,
            Kind::MenuRow => Kind::MenuRow,
            Kind::Constraints {
                min_width,
                max_width,
                min_height,
                max_height,
            } => Kind::Constraints {
                min_width: *min_width,
                max_width: *max_width,
                min_height: *min_height,
                max_height: *max_height,
            },
            Kind::StretchRow => Kind::StretchRow,
            Kind::Terminal {
                id,
                options,
                visible,
                on_close,
            } => Kind::Terminal {
                id: *id,
                options: options.clone(),
                visible: *visible,
                on_close: token(on_close),
            },
            Kind::Column => Kind::Column,
            Kind::Text(t) => Kind::Text(t.clone()),
            Kind::Icon(i) => Kind::Icon(i.clone()),
            Kind::Area(samples) => Kind::Area(samples.clone()),
            Kind::Plot(data) => Kind::Plot(data.clone()),
            Kind::Chart { data, options } => Kind::Chart {
                data: data.clone(),
                options: *options,
            },
            Kind::Sparkline { values, variant } => Kind::Sparkline {
                values: values.clone(),
                variant: *variant,
            },
            Kind::Native(native) => Kind::Native(native.clone()),
            Kind::Input {
                mode,
                key,
                value,
                hint,
                action,
            } => Kind::Input {
                mode: *mode,
                key: key.clone(),
                value: value.clone(),
                hint: hint.clone(),
                action: token(action),
            },
        };
        patches.push(Patch {
            path: path.clone(),
            children: new.children.len(),
            order: order.unwrap_or_default(),
            kind,
            style: new.style.clone(),
            press: new.press.as_ref().map(token),
            context: new.context.as_ref().map(token),
            clipboard: new.clipboard.clone(),
        });
    }
    for (i, child) in new.children.iter().enumerate() {
        let index = if reordered {
            patches[patch_index].order[i]
        } else {
            Some(i)
        };
        let prev = old.and_then(|o| o.children.get(index?));
        if prev.is_some_and(|p| Arc::ptr_eq(p, child)) {
            continue;
        }
        path.push(i);
        visit(prev.map(AsRef::as_ref), child, path, patches);
        path.pop();
    }
}
