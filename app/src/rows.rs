//! Generic list model: Rust pushes row changes so views keep scroll position and delegates.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!(<QtCore/QAbstractListModel>);
        type QAbstractListModel;

        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qvector.h");
        type QVector_i32 = cxx_qt_lib::QVector<i32>;
    }

    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[base = QAbstractListModel]
        #[qproperty(QStringList, roles)]
        #[qproperty(i32, count)]
        type RowModel = super::RowModelRust;

        #[cxx_override]
        fn data(self: &RowModel, index: &QModelIndex, role: i32) -> QVariant;

        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &RowModel, parent: &QModelIndex) -> i32;

        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &RowModel) -> QHash_i32_QByteArray;

        #[qinvokable]
        fn get(self: &RowModel, row: i32, role: &QString) -> QVariant;

        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(self: Pin<&mut RowModel>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut RowModel>);
        #[inherit]
        #[cxx_name = "beginRemoveRows"]
        unsafe fn begin_remove_rows(self: Pin<&mut RowModel>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endRemoveRows"]
        unsafe fn end_remove_rows(self: Pin<&mut RowModel>);
        #[inherit]
        #[cxx_name = "beginMoveRows"]
        unsafe fn begin_move_rows(self: Pin<&mut RowModel>, source: &QModelIndex, first: i32, last: i32, destination: &QModelIndex, child: i32) -> bool;
        #[inherit]
        #[cxx_name = "endMoveRows"]
        unsafe fn end_move_rows(self: Pin<&mut RowModel>);
        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut RowModel>);
        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut RowModel>);
        #[inherit]
        #[cxx_name = "index"]
        fn model_index(self: &RowModel, row: i32, column: i32, parent: &QModelIndex) -> QModelIndex;
        #[inherit]
        #[cxx_name = "dataChanged"]
        fn data_changed(self: Pin<&mut RowModel>, top_left: &QModelIndex, bottom_right: &QModelIndex, roles: &QVector_i32);
    }
}

use core::pin::Pin;
use std::collections::HashSet;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant, QVector};

const FIRST_ROLE: i32 = 257;

pub type Row = Vec<QVariant>;

#[derive(Default)]
pub struct RowModelRust {
    roles: cxx_qt_lib::QStringList,
    count: i32,
    rows: Vec<Row>,
}

impl qobject::RowModel {
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        self.rows
            .get(index.row() as usize)
            .and_then(|r| r.get((role - FIRST_ROLE) as usize))
            .cloned()
            .unwrap_or_default()
    }

    fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rows.len() as i32
    }

    fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut h = QHash::default();
        for (i, name) in self.roles.iter().enumerate() {
            h.insert(FIRST_ROLE + i as i32, QByteArray::from(name.to_string().as_str()));
        }
        h
    }

    fn get(&self, row: i32, role: &QString) -> QVariant {
        let Some(i) = self.roles.iter().position(|r| r == role) else { return QVariant::default() };
        self.data(&self.model_index(row, 0, &QModelIndex::default()), FIRST_ROLE + i as i32)
    }

    fn sync_count(mut self: Pin<&mut Self>) {
        let n = self.rows.len() as i32;
        self.as_mut().set_count(n);
    }

    pub fn reset(mut self: Pin<&mut Self>, rows: Vec<Row>) {
        unsafe { self.as_mut().begin_reset_model() };
        self.as_mut().rust_mut().rows = rows;
        unsafe { self.as_mut().end_reset_model() };
        self.sync_count();
    }

    pub fn insert(mut self: Pin<&mut Self>, at: usize, rows: Vec<Row>) {
        if rows.is_empty() {
            return;
        }
        let (first, last) = (at as i32, (at + rows.len() - 1) as i32);
        unsafe { self.as_mut().begin_insert_rows(&QModelIndex::default(), first, last) };
        self.as_mut().rust_mut().rows.splice(at..at, rows);
        unsafe { self.as_mut().end_insert_rows() };
        self.sync_count();
    }

    pub fn remove(mut self: Pin<&mut Self>, at: usize, n: usize) {
        if n == 0 {
            return;
        }
        unsafe { self.as_mut().begin_remove_rows(&QModelIndex::default(), at as i32, (at + n - 1) as i32) };
        self.as_mut().rust_mut().rows.drain(at..at + n);
        unsafe { self.as_mut().end_remove_rows() };
        self.sync_count();
    }

    /// Keyed by each row's first value: changed rows update in place, a few joins/leaves become
    /// single inserts/removals, reorders become moves. Mass changes reset.
    pub fn sync(mut self: Pin<&mut Self>, rows: Vec<Row>) {
        let key = |r: &Row| r.first().and_then(|v| v.value::<QString>()).map(|s| s.to_string()).unwrap_or_default();
        let old: Vec<String> = self.rows.iter().map(key).collect();
        let new: Vec<String> = rows.iter().map(key).collect();
        if old != new {
            let new_set: HashSet<&String> = new.iter().collect();
            let old_set: HashSet<&String> = old.iter().collect();
            let gone = old.iter().filter(|k| !new_set.contains(k)).count();
            let added = new.iter().filter(|k| !old_set.contains(k)).count();
            if old.is_empty() || gone + added > 50 || new_set.len() != new.len() || old_set.len() != old.len() {
                return self.reset(rows);
            }
            let mut kept: Vec<String> = Vec::with_capacity(new.len());
            for i in (0..old.len()).rev() {
                if !new_set.contains(&old[i]) {
                    self.as_mut().remove(i, 1);
                }
            }
            kept.extend(old.iter().filter(|k| new_set.contains(k)).cloned());
            for (i, k) in new.iter().enumerate() {
                if !old_set.contains(k) {
                    self.as_mut().insert(i, vec![rows[i].clone()]);
                    kept.insert(i, k.clone());
                }
            }
            if kept.iter().zip(&new).filter(|(a, b)| a != b).count() > 50 {
                return self.reset(rows);
            }
            for (i, k) in new.iter().enumerate() {
                if kept[i] != *k {
                    let Some(j) = kept.iter().skip(i).position(|x| x == k) else { return self.reset(rows) };
                    if !self.as_mut().move_row(i + j, i) {
                        return self.reset(rows);
                    }
                    let moved = kept.remove(i + j);
                    kept.insert(i, moved);
                }
            }
        }
        for (i, r) in rows.into_iter().enumerate() {
            if self.rows[i] != r {
                self.as_mut().update(i, r);
            }
        }
    }

    fn move_row(mut self: Pin<&mut Self>, from: usize, to: usize) -> bool {
        let root = QModelIndex::default();
        if !unsafe { self.as_mut().begin_move_rows(&root, from as i32, from as i32, &root, to as i32) } {
            return false;
        }
        let row = self.as_mut().rust_mut().rows.remove(from);
        self.as_mut().rust_mut().rows.insert(to, row);
        unsafe { self.as_mut().end_move_rows() };
        true
    }

    pub fn update(mut self: Pin<&mut Self>, at: usize, row: Row) {
        if at >= self.rows.len() {
            return;
        }
        self.as_mut().rust_mut().rows[at] = row;
        let idx = self.model_index(at as i32, 0, &QModelIndex::default());
        self.data_changed(&idx, &idx, &QVector::default());
    }
}

#[macro_export]
macro_rules! row {
    ($($v:expr),* $(,)?) => { vec![$(cxx_qt_lib::QVariant::from(&$v)),*] };
}

pub fn model<'a>(p: Option<std::ptr::NonNull<qobject::RowModel>>) -> Option<Pin<&'a mut qobject::RowModel>> {
    // SAFETY: QML deletes a model only after its owner (declared first) or after unbinding it
    // (onDestruction). Row changes call into QML synchronously: hold no borrow across one whose
    // delegates or handlers call back into the client (ChatPage binds and unbinds conversations).
    p.map(|p| unsafe { Pin::new_unchecked(&mut *p.as_ptr()) })
}
