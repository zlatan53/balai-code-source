//! Analyse les disques et affiche le résultat, sans rien modifier.
//! `cargo run --release -p balai-core --example analyse`

use balai_core::{advice, clean, clues, drives, human, now, scan, twins};
use std::sync::atomic::Ordering::Relaxed;

fn main() {
    let all = drives::list();
    let roots: Vec<_> = all.iter().map(|d| d.root.clone()).collect();
    let (p, t) = (scan::Progress::default(), std::time::Instant::now());
    let tree = scan::scan(&roots, &p);
    let files = p.files.load(Relaxed);
    println!("{files} fichiers, {} refusés, {:.1} s", p.denied.load(Relaxed), t.elapsed().as_secs_f32());
    let mut items = advice::items(&tree, &clues::Clues::load(), now());
    twins::duplicates(&mut items, &p.stop);
    println!("doublons : {:.1} s", t.elapsed().as_secs_f32());
    twins::extracted(&tree, &mut items);
    println!("archives : {:.1} s", t.elapsed().as_secs_f32());
    for v in [advice::Verdict::Delete, advice::Verdict::Check, advice::Verdict::Keep] {
        let of: Vec<_> = items.iter().filter(|i| i.advice.verdict == v).collect();
        println!("\n== {v:?} : {} éléments, {}", of.len(), human(of.iter().map(|i| i.size).sum()));
        for i in of.iter().take(if v == advice::Verdict::Keep { 14 } else { 34 }) {
            println!("{:>8} {:?} {} | {} [{:?}]", human(i.size), i.cat, i.name, i.advice.reason, i.advice.action);
        }
    }
    println!("\n== Nettoyage");
    for t in clean::targets() {
        println!("{:>9}  {}{}", human(clean::measure(&t)), t.name, if t.admin { " (admin)" } else { "" });
    }
}
