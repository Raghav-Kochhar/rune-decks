//! Deck model: schema, data binding, validation, patching and migration.

pub mod data_bind;
pub mod expand;
pub mod migrate;
pub mod patch;
pub mod schema;
pub mod style;
pub mod validate;

use crate::model::schema::{ItemFile, NodeFile, SeriesFile};

pub(crate) fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

pub(crate) fn leak_series(series: Vec<SeriesFile>) -> &'static [(&'static str, &'static [f32])] {
    let series: Vec<(&'static str, &'static [f32])> = series
        .into_iter()
        .map(|line| {
            let values: &'static [f32] = Box::leak(line.values.into_boxed_slice());
            (leak(line.label), values)
        })
        .collect();
    Box::leak(series.into_boxed_slice())
}

pub(crate) fn leak_strings(v: Vec<String>) -> &'static [&'static str] {
    Box::leak(
        v.into_iter()
            .map(leak)
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}

pub(crate) fn leak_rows(v: Vec<ItemFile>) -> &'static [(&'static str, &'static str)] {
    Box::leak(
        v.into_iter()
            .map(|item| (leak(item.term), leak(item.desc)))
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}

pub(crate) fn leak_nodes(v: Vec<NodeFile>) -> &'static [(&'static str, &'static str)] {
    Box::leak(
        v.into_iter()
            .map(|node| (leak(node.name), leak(node.desc)))
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    )
}

pub(crate) fn leak_steps(v: Vec<usize>) -> &'static [usize] {
    Box::leak(v.into_boxed_slice())
}

pub(crate) fn leak_table(rows: Vec<Vec<String>>) -> &'static [&'static [&'static str]] {
    let rows: Vec<&'static [&'static str]> = rows
        .into_iter()
        .map(|row| leak_strings(row) as &'static [&'static str])
        .collect();
    Box::leak(rows.into_boxed_slice())
}
