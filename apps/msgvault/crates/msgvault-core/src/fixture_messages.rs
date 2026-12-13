use crate::fixture::*;

impl Builder<'_> {
    pub(super) fn email_thread(
        &mut self,
        source: i64,
        me: Person,
        person: Person,
        script: &Script,
        minutes_ago: i64,
        round: usize,
        gmail: bool,
    ) -> Result<()> {
        let subject = if round == 0 {
            script.subject.to_owned()
        } else {
            format!(
                "{} ({})",
                script.subject,
                ["", "follow-up", "archive"][round.min(2)]
            )
        };
        let conversation = self.conversation(source, "email_thread", &subject)?;
        let turns = script.turns.len() as i64;
        // The newest IMAP thread is always unread, so \Seen handling stays covered.
        let unread = (!gmail && minutes_ago < 500)
            || self.rng.chance(if round == 0 {
                45
            } else {
                15
            });
        let starred = self.rng.chance(18);
        let important = self.rng.chance(30);
        for (index, (from_me, body)) in script.turns.iter().enumerate() {
            let last = index as i64 == turns - 1;
            let sent_at = self.now
                - Duration::minutes(
                    minutes_ago + (turns - 1 - index as i64) * (47 + round as i64 * 31),
                );
            let (from, to) = if *from_me {
                (me, person)
            } else {
                (person, me)
            };
            let is_html = body.starts_with('<');
            let mut labels: Vec<String> = Vec::new();
            if gmail {
                labels.push(
                    if *from_me {
                        "SENT"
                    } else {
                        "INBOX"
                    }
                    .into(),
                );
                if last && unread && !from_me {
                    labels.push("UNREAD".into());
                }
                if last && starred {
                    labels.push("STARRED".into());
                }
                if important {
                    labels.push("IMPORTANT".into());
                }
                labels.extend(script.labels.iter().map(|l| (*l).to_owned()));
                if round == 2 {
                    labels.retain(|l| l != "INBOX");
                }
            } else {
                labels.push(
                    if *from_me {
                        "Sent"
                    } else {
                        "INBOX"
                    }
                    .into(),
                );
            }
            let cc = if index == 0 && self.rng.chance(30) {
                let other = self.rng.pick(PEOPLE);
                vec![(other.name.to_owned(), other.email.to_owned())]
            } else {
                Vec::new()
            };
            let draft = Draft {
                conversation,
                source,
                kind: "email",
                subject: Some(if index == 0 || subject.starts_with("Re:") {
                    subject.clone()
                } else {
                    format!("Re: {subject}")
                }),
                from: (from.name.to_owned(), from.email.to_owned()),
                to: vec![(to.name.to_owned(), to.email.to_owned())],
                cc,
                sent_at: Some(sent_at),
                text: (!is_html).then(|| (*body).to_owned()),
                html: is_html.then(|| (*body).to_owned()),
                from_me: *from_me,
                labels,
                removed_upstream: round == 2 && index == 0 && self.rng.chance(50),
                raw_only: gmail && round == 1 && script.subject.starts_with("Hiking"),
            };
            let id = self.message(draft)?;
            if !gmail {
                let flags = if *from_me || !(last && unread) {
                    if last && starred {
                        r#"["\\Seen","\\Flagged"]"#
                    } else {
                        r#"["\\Seen"]"#
                    }
                } else {
                    "[]"
                };
                let mailbox = if *from_me {
                    "Sent"
                } else {
                    "INBOX"
                };
                self.conn.execute(
                    "INSERT INTO imap_message_memberships (source_id, mailbox, uidvalidity, uid, message_id, flags)
                     VALUES (?1, ?2, 1, ?3, ?4, ?5)",
                    params![source, mailbox, id, id, flags],
                )?;
            }
            if last && let Some((filename, mime)) = script.attachment {
                let packed = self.summary.attachments % 3 == 1;
                self.attachment(id, filename, mime, &subject, packed)?;
            }
        }
        Ok(())
    }

    pub(super) fn newsletter(
        &mut self,
        source: i64,
        sender: &Sender,
        issue: usize,
        minutes_ago: i64,
    ) -> Result<()> {
        let subject = match sender.category {
            "CATEGORY_PROMOTIONS" => format!("{}: up to 40% off — this weekend only", sender.name),
            "CATEGORY_SOCIAL" => format!("{}: your weekly recap is here", sender.name),
            _ => format!("{} — issue #{}", sender.name, 180 + issue),
        };
        let html = format!(
            "<h1>{name}</h1><p>Hi Alex, here's what's new this week.</p>\
             <h3>Highlights</h3><ul><li>A deep dive into <b>zero-copy parsing</b></li>\
             <li>Five tools we couldn't live without</li><li>Community spotlight: local-first software</li></ul>\
             <blockquote>“The best archive is the one you own.”</blockquote>\
             <p><a href=\"https://example.com/read\">Read the full issue →</a></p>\
             <p><small>You're receiving this because you subscribed. <a href=\"https://example.com/unsubscribe\">Unsubscribe</a></small></p>",
            name = sender.name
        );
        let conversation = self.conversation(source, "email_thread", &subject)?;
        let mut labels = vec!["INBOX".to_owned(), sender.category.to_owned()];
        if self.rng.chance(55) {
            labels.push("UNREAD".into());
        }
        self.message(Draft {
            conversation,
            source,
            kind: "email",
            subject: Some(subject),
            from: (sender.name.to_owned(), sender.email.to_owned()),
            to: vec![(ME_GMAIL.name.to_owned(), ME_GMAIL.email.to_owned())],
            sent_at: Some(self.now - Duration::minutes(minutes_ago)),
            html: Some(html),
            labels,
            ..Draft::default()
        })?;
        Ok(())
    }

    pub(super) fn chat(
        &mut self,
        source: i64,
        kind: &'static str,
        conversation_type: &str,
        title: &str,
        lines: &[(usize, &str)],
        minutes_ago: i64,
    ) -> Result<()> {
        let conversation = self.conversation(source, conversation_type, title)?;
        let count = lines.len() as i64;
        for (index, (who, text)) in lines.iter().enumerate() {
            let (name, address) = match PEOPLE.get(*who) {
                Some(person) if kind == "slack" => {
                    (person.name.to_owned(), person.email.to_owned())
                },
                Some(person) => (person.name.to_owned(), format!("+1415555{:04}", 1000 + who)),
                None if kind == "slack" => (ME_WORK.name.to_owned(), ME_WORK.email.to_owned()),
                None => (ME_GMAIL.name.to_owned(), "+14155550123".to_owned()),
            };
            self.message(Draft {
                conversation,
                source,
                kind,
                from: (name, address),
                sent_at: Some(
                    self.now - Duration::minutes(minutes_ago + (count - index as i64) * 6),
                ),
                text: Some((*text).to_owned()),
                from_me: *who == 99,
                ..Draft::default()
            })?;
        }
        Ok(())
    }

    pub(super) fn calendar(&mut self, source: i64) -> Result<()> {
        for (index, (title, description)) in EVENTS.iter().enumerate() {
            let conversation = self.conversation(source, "calendar", title)?;
            self.message(Draft {
                conversation,
                source,
                kind: "calendar_event",
                subject: Some((*title).to_owned()),
                from: (ME_GMAIL.name.to_owned(), ME_GMAIL.email.to_owned()),
                sent_at: Some(self.now - Duration::hours(20 + index as i64 * 31)),
                text: Some((*description).to_owned()),
                from_me: true,
                ..Draft::default()
            })?;
        }
        Ok(())
    }
}
