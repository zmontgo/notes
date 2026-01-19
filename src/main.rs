#![feature(iter_intersperse)]

use clap::{Parser, Subcommand};
use directories;
use go_parse_duration::parse_duration;
use murmur3::{self, murmur3_32};
use sled::{self, transaction::TransactionResult};
use snap;
use std::io::Cursor;
use ulid;
use whoami;

/// Simple program to greet a person
#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    #[clap(subcommand)]
    command: ListCommand,
}

#[derive(Subcommand, Debug)]
enum ListCommand {
    List {
        #[arg(short, long)]
        list: bool,
    },
    Create {
        /// Name of the person to greet
        #[arg(group = "insert")]
        name: Vec<String>,

        /// Length of time before reminding
        #[arg(short, long, group = "insert")]
        reminder: Option<String>,
    },
}

struct DatabaseError;

fn main() {
    let args = Args::parse();
    let dir = directories::ProjectDirs::from("com", "zachmontgomery", "notes")
        .expect("Error getting directory.");

    let storage = sled::open(dir.data_dir()).expect("Could not open database");

    match args.command {
        ListCommand::Create { name, reminder } => {
            create_reminder(&storage, name, reminder);
        }
        ListCommand::List { list: _list } => {
            let entries = list(&storage);

            for entry in entries {
                println!("{:?}", entry);
            }
        }
    }
}

fn list(storage: &sled::Db) -> Vec<(String, String)> {
    let local_user = whoami::username().expect("Need a local username");
    let local_user = murmur3_32(&mut Cursor::new(local_user), 0)
        .expect("Hashing failed")
        .to_string();

    let processed = storage
        .scan_prefix(local_user)
        .map(|r| {
            let r = r.unwrap();

            let k = String::from_utf8(r.0.to_vec()).unwrap();

            let mut decoder = snap::raw::Decoder::new();
            let to_process = decoder.decompress_vec(&r.1).unwrap();
            (k, String::from_utf8(to_process).unwrap())
        })
        .collect();

    processed
}

fn create_reminder(storage: &sled::Db, name: Vec<String>, reminder: Option<String>) {
    let reminder = match reminder {
        Some(reminder) => match parse_duration(&reminder) {
            Ok(reminder) => Some(reminder),
            Err(e) => return eprintln!("Error: {:?}", e),
        },
        None => None,
    };

    let local_user = whoami::username().expect("Need a local username");
    let local_user = murmur3_32(&mut Cursor::new(local_user), 0).expect("Hashing failed");

    let note_id = ulid::Ulid::new();
    let note_content_key = format!("{}:{}:{}", local_user, note_id, "c");
    let note_reminder_key = format!("{}:{}:{}", local_user, note_id, "r");

    let mut encoder = snap::raw::Encoder::new();
    let raw_content: Vec<u8> = name
        .iter()
        .intersperse(&" ".to_string())
        .flat_map(|element| element.as_bytes().iter().copied())
        .collect();
    let note_content = encoder
        .compress_vec(&raw_content)
        .expect("Could not compress data!");

    let transaction_result: TransactionResult<(), DatabaseError> = storage.transaction(|tx_db| {
        tx_db.insert(note_content_key.as_bytes(), note_content.clone())?;

        if let Some(reminder_duration) = reminder {
            tx_db.insert(
                note_reminder_key.as_bytes(),
                reminder_duration.to_ne_bytes().to_vec(),
            )?;
        }
        Ok(())
    });

    match transaction_result {
        Ok(_) => println!("Inserted."),
        Err(_) => eprint!("Failed."),
    }
}
