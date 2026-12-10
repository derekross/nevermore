//! Column model backed by Rust. M1: demo data, filled from a worker thread
//! the same way the relay pipeline will fill it.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++Qt" {
        include!(<QtCore/QAbstractListModel>);
        #[qobject]
        type QAbstractListModel;
    }

    unsafe extern "C++" {
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
    }

    extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[qml_element]
        type FeedModel = super::FeedModelRust;
    }

    impl cxx_qt::Threading for FeedModel {}

    extern "RustQt" {
        #[qinvokable]
        #[cxx_name = "loadDemo"]
        fn load_demo(self: Pin<&mut FeedModel>, set: &QString);

        #[qinvokable]
        #[cxx_override]
        fn data(self: &FeedModel, index: &QModelIndex, role: i32) -> QVariant;

        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &FeedModel) -> QHash_i32_QByteArray;

        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &FeedModel, parent: &QModelIndex) -> i32;
    }

    unsafe extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginInsertRows"]
        unsafe fn begin_insert_rows(self: Pin<&mut FeedModel>, parent: &QModelIndex, first: i32, last: i32);
        #[inherit]
        #[cxx_name = "endInsertRows"]
        unsafe fn end_insert_rows(self: Pin<&mut FeedModel>);
    }
}

use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QByteArray, QHash, QHashPair_i32_QByteArray, QModelIndex, QString, QVariant};

const ROLE_AUTHOR: i32 = 0x0101;
const ROLE_CONTENT: i32 = 0x0102;

const ROLE_AGE: i32 = 0x0103;

#[derive(Default)]
pub struct FeedModelRust {
    rows: Vec<Row>,
    started: bool,
}

struct Row {
    author: String,
    content: String,
    age: String,
}

fn demo_rows(set: &str) -> Vec<(&'static str, &'static str, &'static str)> {
    match set {
        "articles" => vec![
            ("Derek Ross", "Your key got owned. Now what? A stolen key can't be fixed with cryptography alone.", "2d"),
            ("Mara Quill", "Notes on running a relay for one: what a personal relay is good for.", "3d"),
            ("Otto Vance", "A field guide to follow packs: how to build a pack people actually use.", "5d"),
        ],
        "notifications" => vec![
            ("Mara Quill", "zapped your note 2,100 sats", "4m"),
            ("Otto Vance", "replied: the outbox rewrite is a big deal for small relays", "12m"),
            ("Ines Harlow", "started following you", "1h"),
        ],
        _ => vec![
            ("Mara Quill", "Spent the evening moving my follow list to a new relay set. Outbox model finally makes sense when you watch it route.", "4m"),
            ("Otto Vance", "Manchester rooftops after the last talk of the night.", "21m"),
            ("Ines Harlow", "Live now: building a Blossom mirror from scratch. Come heckle.", "1h"),
            ("Sol Rhee", "Reminder that a follow pack is just a list with a nice name. Make one for your niche.", "2h"),
            ("Kai Morrow", "Shipped key rotation docs. Feedback welcome, especially from people who have lived it.", "3h"),
        ],
    }
}

impl qobject::FeedModel {
    pub fn load_demo(mut self: Pin<&mut Self>, set: &QString) {
        if self.started {
            return;
        }
        self.as_mut().rust_mut().started = true;
        let rows = demo_rows(&set.to_string());
        let qt_thread = self.qt_thread();
        // Deliver from a worker thread, oldest first, inserting at the top:
        // the same path live relay events will take.
        std::thread::spawn(move || {
            for (author, content, age) in rows.into_iter().rev() {
                std::thread::sleep(std::time::Duration::from_millis(40));
                let row = Row { author: author.into(), content: content.into(), age: age.into() };
                if qt_thread
                    .queue(move |mut this| unsafe {
                        this.as_mut().begin_insert_rows(&QModelIndex::default(), 0, 0);
                        this.as_mut().rust_mut().rows.insert(0, row);
                        this.as_mut().end_insert_rows();
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
    }

    pub fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let Some(row) = self.rows.get(index.row() as usize) else {
            return QVariant::default();
        };
        match role {
            ROLE_AUTHOR => QVariant::from(&QString::from(row.author.as_str())),
            ROLE_CONTENT => QVariant::from(&QString::from(row.content.as_str())),
            ROLE_AGE => QVariant::from(&QString::from(row.age.as_str())),
            _ => QVariant::default(),
        }
    }

    pub fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        roles.insert(ROLE_AUTHOR, QByteArray::from("author"));
        roles.insert(ROLE_CONTENT, QByteArray::from("content"));
        roles.insert(ROLE_AGE, QByteArray::from("age"));
        roles
    }

    pub fn row_count(&self, _parent: &QModelIndex) -> i32 {
        self.rows.len() as i32
    }
}
