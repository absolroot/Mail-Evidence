use anyhow::Result;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use view_logic::*;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn emails() -> Vec<PathBuf> {
    ["Inbox.mbox", "Sent.mbox"]
        .map(|n| root().join("../tests/fixtures/readme-demo").join(n))
        .to_vec()
}
#[test]
fn discovery_respects_roots_scope_and_staged_reads() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let sub = tmp.path().join("archive");
    fs::create_dir(&sub)?;
    let direct = tmp.path().join("Inbox.mbox");
    fs::copy(&emails()[0], &direct)?;
    let partial = sub.join("Partial.mbox");
    fs::copy(root().join("tools/samples/Partial.mbox"), &partial)?;
    let missing = tmp.path().join("absent.eml");
    let store = sub.join("archive.OST");
    fs::write(&store, [])?;
    fs::write(sub.join("unknown.txt"), [])?;
    let mut t = SearchTarget {
        path: tmp.path().to_owned(),
        recurse: false,
        is_file: false,
    };
    let c = Cancel::default();
    let single = scan_mail(&[t.clone()], false, &c)?;
    assert_eq!(single.hits.len(), 1);
    assert_eq!(single.hits[0].path, direct);
    t.recurse = true;
    let all = scan_mail(&[t.clone(), t.clone()], false, &c)?;
    assert_eq!(all.hits.len(), 3);
    assert!(all.hits.iter().all(|h| h.root == tmp.path()));
    let stores = scan_mail(&[t.clone()], true, &c)?;
    assert_eq!(stores.hits.len(), 1);
    assert_eq!(stores.hits[0].path, store);
    let bad = scan_mail(
        &[SearchTarget {
            path: missing.clone(),
            ..t.clone()
        }],
        false,
        &c,
    )?;
    assert!(bad.hits.is_empty() && !bad.issues.is_empty());
    let old = Mail::open(std::slice::from_ref(&direct), &c)?;
    let mut staged = Mail::prepare(&[direct, partial, missing.clone()], &c)?;
    assert_eq!(staged.info.sources.len(), 2);
    assert_eq!(staged.info.skipped.len(), 1);
    assert_eq!(staged.info.skipped[0].path, missing);
    assert!(!staged.info.skipped[0].reason.is_empty());
    assert!(staged.info.sources[1].first_issue.is_some());
    assert_eq!(staged.info.sources[0].sha256, old.info.sources[0].sha256);
    assert_eq!(staged.search(&Query::default())?.total, old.info.total + 1);
    let none = Mail::prepare(&[missing], &c)?;
    assert_eq!(
        (
            none.info.total,
            none.info.sources.len(),
            none.info.skipped.len()
        ),
        (0, 0, 1)
    );
    c.stop();
    assert!(scan_mail(&[t], false, &c).is_err());
    Ok(())
}

#[test]
fn scoped_mail_queries_use_the_core_filters() -> Result<()> {
    let mut mail = Mail::open(&emails(), &Cancel::default())?;
    let b = Boundary {
        day: "2025-11-21".into(),
        time: "16:20".into(),
    };
    let mut c = Conditions {
        mail_field: 7,
        attachment: Some(true),
        sender: "avery".into(),
        recipient: "lina".into(),
        subject: "poster".into(),
        bounds: [b.clone(), b],
        ..Default::default()
    };
    let mut q = Query {
        conditions: c.clone().into(),
        text: "market-stall-map.png".into(),
        ..Default::default()
    };
    let result = mail.search(&q)?;
    assert_eq!(result.total, 1);
    assert_eq!(result.rows[0].name, "Harbor Market poster and booth map");
    c.attachment = Some(false);
    q.conditions = c.clone().into();
    assert_eq!(mail.search(&q)?.total, 0);
    c.attachment = None;
    c.mail_field = 1;
    q.conditions = c.into();
    assert_eq!(mail.search(&q)?.total, 0);
    q = Query {
        conditions: Conditions {
            clues: 255,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let hits = mail.search(&q)?;
    assert_eq!(hits.total, 2);
    Ok(())
}

#[test]
fn source_reports_keep_mail_and_file_read_problems_separate() -> Result<()> {
    let partial = root().join("tools/samples/Partial.mbox");
    let reference = emails().remove(0);
    let mut run = Session::open(
        Product::Mail,
        &[partial.clone(), reference],
        &Cancel::default(),
    )?;
    let summary = &run.manifest().sources[0];
    assert_eq!((summary.rows, summary.file_issues), (1, 1));
    assert_eq!(
        summary.sha256.to_ascii_lowercase(),
        format!("{:x}", Sha256::digest(fs::read(partial)?))
    );
    let n = summary.issues;
    let details = run.problems(0, 0)?;
    assert_eq!(details.len(), n);
    assert_eq!(details[0].code, "mbox-envelope");
    assert!(!details[0].can_open);
    assert_eq!(details[0].range.as_ref().unwrap().offset, 0);
    assert!(details.iter().any(|p| p.can_open && p.record_id.is_some()));
    assert!(run.problems(0, n).is_err());
    assert!(run.problems(1, 0)?.is_empty());
    assert!(run.problems(2, 0).is_err());
    Ok(())
}

#[test]
fn conversation_preserves_header_owners_and_unresolved_candidates() -> Result<()> {
    let dir = root().join("../tests/fixtures/conversation-history");
    let mut paths = ["01-original.eml", "02-change.eml", "03-follow-up.eml"]
        .map(|n| dir.join(n))
        .to_vec();
    let mut mail = Mail::open(&paths, &Cancel::default())?;
    let change = mail
        .search(&Query {
            source: Some(mail.info.sources[1].id.clone()),
            ..Default::default()
        })?
        .rows
        .remove(0);
    let t = mail.conversation(&change)?;
    assert_eq!(t.status, "Changed");
    assert_eq!(
        (t.comparable, t.unresolved, t.members.len(), t.links.len()),
        (1, 1, 3, 5)
    );
    assert_eq!(t.links.iter().filter(|l| l.basis).count(), 2);
    for l in &t.links {
        let m = t.members.iter().find(|m| m.id == l.owner).unwrap();
        let r = l.range.as_ref().unwrap();
        let data = mail.raw(m, r.offset, r.length as usize)?;
        assert!(String::from_utf8_lossy(data.selected()).contains(&l.message_id));
        assert_eq!(l.previous, m.id == change.id);
    }
    for (side, expected) in [
        (t.earlier.as_ref().unwrap(), "case+original@example.com"),
        (t.current.as_ref().unwrap(), "case+updated@example.com"),
    ] {
        let m = t.members.iter().find(|m| m.id == side.id).unwrap();
        let reply = side.fields.iter().find(|f| f.name == "Reply-To").unwrap();
        let r = reply.range.as_ref().unwrap();
        assert_eq!(reply.value, expected);
        assert!(
            String::from_utf8_lossy(mail.raw(m, r.offset, r.length as usize)?.selected())
                .contains(expected)
        );
    }
    assert_eq!(mail.conversation(&t.members[0])?.status, "NoReference");
    assert_eq!(mail.conversation(&t.members[2])?.status, "Unchanged");
    drop(mail);
    let tmp = tempfile::tempdir()?;
    let duplicate = tmp.path().join("another.eml");
    fs::copy(&paths[0], &duplicate)?;
    paths.push(duplicate);
    let mut mail = Mail::open(&paths, &Cancel::default())?;
    let change = mail
        .search(&Query {
            source: Some(mail.info.sources[1].id.clone()),
            ..Default::default()
        })?
        .rows
        .remove(0);
    let t = mail.conversation(&change)?;
    assert!(t.earlier.is_none());
    assert_eq!(t.status, "NoComparableMail");
    assert_eq!(t.links.iter().filter(|l| l.candidate_count == 2).count(), 4);
    Ok(())
}

#[test]
fn preview_distinguishes_text_archive_and_unsupported_content() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let sample = tmp.path().join("preview.eml");
    let message = concat!(
        "From: a@example.test\r\nTo: b@example.test\r\nSubject: Preview\r\n",
        "MIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=test\r\n\r\n",
        "--test\r\nContent-Type: text/plain\r\n\r\nBody\r\n",
        "--test\r\nContent-Type: text/plain\r\nContent-Disposition: attachment; filename=note.txt\r\n\r\nHello\r\n",
        "--test\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=sample.zip\r\n",
        "Content-Transfer-Encoding: base64\r\n\r\n",
        "UEsDBBQAAAAAAAAAIQC72V95CgAAAAoAAAAKAAAAc2FtcGxlLnR4dGF0dGFjaG1lbnRQSwECFAAUAAAAAAAAACEAu9lfeQoAAAAKAAAACgAAAAAAAAAAAAAAgAEAAAAAc2FtcGxlLnR4dFBLBQYAAAAAAQABADgAAAAyAAAAAAA=\r\n",
        "--test\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=item.xyz\r\n\r\n?\r\n--test--\r\n"
    );
    fs::write(&sample, message)?;
    let mut mail = Mail::open(std::slice::from_ref(&sample), &Cancel::default())?;
    let row = mail.search(&Query::default())?.rows.remove(0);
    let files = mail.detail(&row)?.attachments;
    assert_eq!(files.len(), 3);
    let text = mail.preview(&row, &files[0])?.text.unwrap();
    assert_eq!(text.kind, 0);
    assert_eq!(text.text.trim(), "Hello");
    let archive = mail.preview(&row, &files[1])?.text.unwrap();
    assert_eq!(archive.kind, 1);
    assert!(archive.text.contains("sample.txt") && !archive.encrypted);
    assert!(mail.preview(&row, &files[2]).is_err());
    assert_eq!(fs::read(&sample)?, message.as_bytes());
    Ok(())
}

#[test]
fn mail_investigation() -> Result<()> {
    let mut mail = Mail::open(&emails(), &Cancel::default())?;
    assert_eq!(mail.info.total, 24);
    let mut query = Query {
        text: "poster".into(),
        ..Default::default()
    };
    let page = mail.search(&query)?;
    assert_eq!(page.total, 3);
    let m = page
        .rows
        .iter()
        .find(|m| m.name.contains("poster and booth"))
        .unwrap();
    let detail = mail.detail(m)?;
    let map = detail
        .attachments
        .iter()
        .find(|a| a.name == "market-stall-map.png")
        .unwrap();
    assert_eq!(map.size, Some(33499));
    let preview = mail.preview(m, map)?;
    assert!(preview.text.is_none() && preview.width > 0 && preview.height > 0);
    assert_eq!(
        preview.bgra.len(),
        (preview.width * preview.height * 4) as usize
    );
    let tmp = tempfile::tempdir()?;
    let out = tmp.path().join("map.png");
    mail.save(m, Some(map), &out)?;
    assert_eq!(
        format!("{:x}", Sha256::digest(fs::read(out)?)),
        "6086fe7cb4a7a568ef6c04595daa413829ef8983d5c175b65d38f7fa8980110e"
    );
    let message = tmp.path().join("mail.eml");
    mail.save(m, None, &message)?;
    let mut round = Mail::open(&[message], &Cancel::default())?;
    assert_eq!(round.search(&Query::default())?.rows[0].name, m.name);
    query.text.clear();
    query.anomalies = true;
    let page = mail.search(&query)?;
    assert_eq!(page.total, 2);
    let m = page
        .rows
        .iter()
        .find(|m| m.name == "Updated Harbor Market artwork")
        .unwrap();
    let d = mail.detail(m)?;
    assert_eq!((d.findings.len(), d.attachments.len()), (4, 5));
    let f = d
        .findings
        .iter()
        .find(|f| f.value == "invalid-idat.png")
        .unwrap();
    let comparison = f.length_comparison.as_ref().unwrap();
    assert_eq!((comparison.declared, comparison.available), (8200, 37));
    let a = d
        .attachments
        .iter()
        .find(|a| Some(&a.id) == f.attachment.as_ref())
        .unwrap();
    let e = mail.evidence(m, a, f.offset.unwrap(), f.length.unwrap())?;
    assert_eq!(e.offset(), 0x21);
    assert!(matches!(e.origin, Origin::Decoded { .. }));
    assert_eq!(e.hex(), "00 00 20 08");
    Ok(())
}
#[test]
fn cancel_and_missing_input_do_not_replace_previous_case() -> Result<()> {
    let c = Cancel::default();
    c.stop();
    assert!(Session::open(Product::Mail, &emails(), &c).is_err());
    let mut valid = Mail::open(&emails(), &Cancel::default())?;
    let mut paths = emails();
    paths.push(root().join("not-a-mailbox.mbox"));
    assert!(Mail::open(&paths, &Cancel::default()).is_err());
    assert_eq!(valid.search(&Query::default())?.total, 24);
    Ok(())
}

#[test]
fn anchor_on_second_page_and_keep_raw_header_source() -> Result<()> {
    let mut mail = Mail::open(&emails(), &Cancel::default())?;
    let q = Query {
        sort: "name+".into(),
        limit: 5,
        start: 5,
        ..Default::default()
    };
    let page = mail.search(&q)?;
    let msg = &page.rows[3];
    let mut rerank = q.clone();
    rerank.order("name");
    let found = mail.anchored(&rerank, Some(&msg.id))?;
    assert!(found.rows.iter().any(|r| r.id == msg.id));
    assert_eq!(found.start % 5, 0);
    let source = mail
        .info
        .sources
        .iter()
        .find(|s| s.id == msg.source)
        .unwrap();
    let data = fs::read(&source.path)?;
    let hash = source.sha256.clone();
    let detail = mail.detail(msg)?;
    for h in &detail.headers {
        let r = h.range.as_ref().unwrap();
        let e = mail.raw(msg, r.offset, r.length as usize)?;
        assert_eq!(
            e.selected(),
            &data[r.offset as usize..(r.offset + r.length) as usize]
        );
        assert_eq!(
            e.origin,
            Origin::Source {
                sha256: hash.clone()
            }
        );
    }
    let r = msg.original.as_ref().unwrap();
    assert!(mail.raw(msg, r.offset + r.length, 1).is_err());
    Ok(())
}
#[test]
fn outlook_sources_match_reference_hashes_and_property_coordinates() -> Result<()> {
    let dir = root().join("../tests/fixtures");
    let read = |name: &str| -> Result<serde_json::Value> {
        Ok(serde_json::from_slice(&fs::read(
            dir.join(format!("{name}-oracle.json")),
        )?)?)
    };
    let messages = read("msg")?;
    for id in ["poiRepeated", "poiHtml", "poiMissing"] {
        let reference = &messages[id];
        let source = root()
            .join("..")
            .join(reference["source"].as_str().unwrap());
        let mut session = Mail::open(&[source], &Cancel::default())?;
        assert_eq!(
            session.info.sources[0].sha256,
            reference["fileSha256"]
                .as_str()
                .unwrap()
                .to_ascii_lowercase()
        );
        let page = session.search(&Query::default())?;
        assert_eq!(page.rows[0].format, "Msg");
        let m = &page.rows[0];
        let detail = session.detail(m)?;
        for (i, field) in detail.stored.iter().enumerate() {
            if let Some(n) = field.length.filter(|n| *n > 0 && *n <= 65536) {
                let bytes = session.read_original(m, Some((i, field)), 0, n as usize)?;
                assert_eq!(bytes.length, n as usize);
                assert!(matches!(
                    bytes.origin,
                    Origin::Property { field: Some(_), .. }
                ));
            }
        }
        if let Some(expected) = reference["header"]["sha256"].as_str() {
            let span = m.original.as_ref().unwrap();
            let data = session.raw(m, 0, span.length as usize)?;
            assert_eq!(
                format!("{:x}", Sha256::digest(data.selected())),
                expected.to_ascii_lowercase()
            );
            assert!(matches!(data.origin, Origin::Property { field: None, .. }));
        } else {
            assert!(m.header_property.is_none());
        }
    }
    Ok(())
}

#[test]
#[ignore = "Requires the external PST and OST reference files in tests/fixtures"]
fn outlook_external_store_references() -> Result<()> {
    let dir = root().join("../tests/fixtures");
    let read = |name: &str| -> Result<serde_json::Value> {
        Ok(serde_json::from_slice(&fs::read(
            dir.join(format!("{name}-oracle.json")),
        )?)?)
    };
    let pst = read("pst")?;
    let ost = read("ost")?;
    for (ext, source) in [
        ("pst", &pst["attachment"]),
        ("ost", &ost["primary"]),
        ("ost", &ost["secondary"]),
    ] {
        let p = dir.join(ext).join(source["file"].as_str().unwrap());
        let mut session = Mail::open(&[p], &Cancel::default())?;
        assert_eq!(
            session.info.sources[0].sha256,
            source["sha256"].as_str().unwrap().to_ascii_lowercase()
        );
        let page = session.search(&Query::default())?;
        let selected = page.rows.first().unwrap();
        let node = selected.folder_nid.unwrap();
        let folders = &session.info.folders;
        let f = folders
            .iter()
            .find(|f| f.node_id == node && f.source_id == selected.source)
            .unwrap();
        let scope = Query {
            source: Some(selected.source.clone()),
            folder: Some(node),
            ..Default::default()
        };
        let parent = f
            .parent_node_id
            .filter(|id| folders.iter().any(|f| f.node_id == *id));
        let exact = session.search(&scope)?;
        assert_eq!(
            exact.total,
            page.rows
                .iter()
                .filter(|m| m.folder_nid == Some(node))
                .count()
        );
        if let Some(folder) = parent {
            let direct = Query {
                folder: Some(folder),
                ..scope
            };
            let ids = |page: Page<Message>| page.rows.into_iter().map(|m| m.id).collect::<Vec<_>>();
            assert!(!ids(session.search(&direct)?).contains(&selected.id));
            assert!(
                ids(session.search(&Query {
                    include_children: true,
                    ..direct
                })?)
                .contains(&selected.id)
            );
        }
        let expected = source["messages"].as_array().unwrap();
        assert_eq!(expected.len(), page.rows.len());
        for item in expected {
            let msg = page
                .rows
                .iter()
                .find(|m| m.message_nid.map(u64::from) == item["messageNid"].as_u64())
                .unwrap();
            assert_eq!(msg.folder_nid.map(u64::from), item["folderNid"].as_u64());
            let detail = session.detail(msg)?;
            assert_eq!(
                detail.attachments.len(),
                item["attachments"].as_array().unwrap().len()
            );
            if let Some(hash) = item["header"]["sha256"].as_str() {
                let data =
                    session.raw(msg, 0, item["header"]["length"].as_u64().unwrap() as usize)?;
                assert!(matches!(data.origin, Origin::Property { field: None, .. }));
                assert_eq!(
                    format!("{:x}", Sha256::digest(data.selected())),
                    hash.to_ascii_lowercase()
                );
            }
        }
    }
    Ok(())
}

#[test]
fn duplicate_date_values_retain_separate_original_ranges() -> Result<()> {
    let folder = root().join("../tests/fixtures/anomaly-ux-complete");
    let mut paths = fs::read_dir(&folder)?
        .filter_map(|entry| entry.ok())
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|s| s == "eml"))
        .collect::<Vec<_>>();
    paths.sort();
    let mut mail = Mail::open(&paths, &Cancel::default())?;
    assert_eq!(mail.info.total, 10);
    let anomalies = mail.search(&Query {
        anomalies: true,
        ..Query::default()
    })?;
    // The current FlowSmoke check includes the short attachment in fixture 09.
    assert_eq!(anomalies.total, 8);
    let ninth = anomalies
        .rows
        .iter()
        .find(|m| m.source == mail.info.sources[8].id)
        .unwrap();
    assert!(
        mail.detail(ninth)?
            .findings
            .iter()
            .any(|f| f.kind == "HeaderMismatch")
    );
    let msg = anomalies
        .rows
        .iter()
        .find(|m| m.source == mail.info.sources[0].id)
        .unwrap();
    let detail = mail.detail(msg)?;
    let finding = detail
        .findings
        .iter()
        .find(|f| f.kind == "DuplicateHeader")
        .unwrap();
    assert_eq!(finding.fields.len(), 2);
    let mut offsets = vec![];
    for row in &finding.fields {
        let span = row.range.as_ref().unwrap();
        let e = mail.raw(msg, span.offset, span.length as usize)?;
        assert!(e.selected().starts_with(b"Date:"));
        offsets.push(e.offset());
    }
    assert!(offsets[0] < offsets[1]);
    Ok(())
}
