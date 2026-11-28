use std::{
    sync::{Arc, atomic::AtomicBool},
    time::Instant,
};
use vijigit_lib::{git::Git, model::*, workspace::Workspace};

#[test]
#[ignore = "explicit 50,000-commit performance fixture"]
fn history_pages_remain_bounded_with_fifty_thousand_commits() {
    let dir = tempfile::TempDir::new().unwrap();
    let git = Git::new("git".into(), dir.path().to_owned());
    git.run(&["init", "-b", "main"], true, None).unwrap();
    let mut input = String::new();
    for i in 0..50000 {
        let message = format!("Commit {i}");
        input.push_str(&format!(
            "commit refs/heads/main\ncommitter Fixture <fixture@example.test> {} +0000\ndata {}\n{}\n\n",
            1700000000 + i,
            message.len(),
            message
        ));
    }
    input.push_str("done\n");
    git.run(&["fast-import", "--quiet"], true, Some(input.as_bytes()))
        .unwrap();
    let workspace = Workspace::new(&dir.path().join("prefs.sqlite")).unwrap();
    let repo = workspace.open(dir.path().to_str().unwrap()).unwrap();
    let started = Instant::now();
    let page = workspace
        .dispatch(
            Request::History {
                filter: Default::default(),
                repo: repo.id,
                skip: 40000,
                search: "".into(),
            },
            Arc::new(AtomicBool::new(false)),
            Arc::new(|_| {}),
        )
        .unwrap();
    assert_eq!(page.as_array().unwrap().len(), 100);
    assert_eq!(page[0]["subject"], "Commit 9999");
    println!("50,000 commits: deep history page loaded in {:?}", started.elapsed());
    assert!(started.elapsed().as_secs() < 5);
}
