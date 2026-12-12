use crate::safety::*;

fn fastmail_trust() -> Vec<String> {
    vec!["messagingengine.com".into(), "fastmail.com".into()]
}

#[test]
fn verified_dmarc_and_tls13_route_passes_with_trusted_gate() -> Result<(), AttachmentError> {
    let raw = concat!(
            "Return-Path: <bounce@stripe.com>\r\n",
            "Authentication-Results: in2-smtp.messagingengine.com;\r\n",
            "    dmarc=pass (p=reject sp=reject dis=none) header.from=stripe.com;\r\n",
            "    dkim=pass header.d=stripe.com header.s=2024q3;\r\n",
            "    spf=pass smtp.mailfrom=bounce@stripe.com client-ip=54.240.14.92;\r\n",
            "    bimi=pass header.d=stripe.com\r\n",
            "Received: from a14-92.smtp-out.stripe.com (a14-92.smtp-out.stripe.com [54.240.14.92])\r\n",
            "    by in2-smtp.messagingengine.com (Postfix) with ESMTPS (TLSv1.3 TLS_AES_256_GCM_SHA384);\r\n",
            "    Mon, 30 Nov 2026 09:14:02 +0000\r\n",
            "DKIM-Signature: v=1; a=rsa-sha256; d=stripe.com; s=2024q3; b=abc\r\n",
            "From: Stripe Billing <billing@stripe.com>\r\n",
            "To: alex@example.com\r\n",
            "Subject: Receipt\r\n\r\nPaid.\r\n",
        )
        .as_bytes();

    let safety = inspect_safety_with_trust(raw, &fastmail_trust())?;
    assert_eq!(safety.verdict, SafetyVerdict::Pass);
    assert_eq!(safety.badge, "Verified · DMARC");
    assert_eq!(safety.route_verdict, SafetyVerdict::Pass);
    assert_eq!(safety.hops.len(), 1);
    assert_eq!(safety.hops[0].host, "in2-smtp.messagingengine.com");
    assert_eq!(
        safety.hops[0].from_host.as_deref(),
        Some("a14-92.smtp-out.stripe.com")
    );
    assert_eq!(safety.hops[0].ip.as_deref(), Some("54.240.14.92"));
    assert_eq!(safety.hops[0].transport, HopTransport::Tls13);
    assert!(safety.hops[0].boundary);
    assert_eq!(safety.hops[0].rdns_match, Some(true));
    assert!(
        safety
            .checks
            .iter()
            .any(|c| c.id == "bimi" && c.status == SafetyVerdict::Pass)
    );
    Ok(())
}

#[test]
fn untrusted_sender_injected_auth_results_never_appear_verified() -> Result<(), AttachmentError> {
    let raw = concat!(
            "Authentication-Results: fake.example; dmarc=pass (p=reject); spf=pass; dkim=pass header.d=bank.example\r\n",
            "From: Bank <security@bank.example>\r\n",
            "To: alex@example.com\r\n",
            "Subject: Reset\r\n\r\nHi.\r\n",
        )
        .as_bytes();

    let no_trust = inspect_safety(raw)?;
    assert_eq!(no_trust.verdict, SafetyVerdict::Neutral);
    assert_eq!(no_trust.badge, "Unverified");
    assert!(no_trust.raw_headers.iter().all(|h| h.untrusted));

    let with_fastmail = inspect_safety_with_trust(raw, &fastmail_trust())?;
    assert_eq!(with_fastmail.verdict, SafetyVerdict::Neutral);
    assert_eq!(with_fastmail.badge, "Unverified");
    Ok(())
}

#[test]
fn plaintext_helo_spoofing_tlsv13_still_reports_plaintext() -> Result<(), AttachmentError> {
    let raw = concat!(
        "Received: from tlsv1.3.attacker.example (with tlsv1.3 [198.51.100.44])\r\n",
        "    by in2-smtp.messagingengine.com with ESMTP for <tlsv1.3@example.com>;\r\n",
        "    Mon, 30 Nov 2026 09:14:02 +0000\r\n",
        "From: Test <a@attacker.example>\r\n",
        "To: alex@example.com\r\n",
        "Subject: Hi\r\n\r\nBody.\r\n",
    )
    .as_bytes();

    let safety = inspect_safety_with_trust(raw, &fastmail_trust())?;
    assert_eq!(safety.hops[0].transport, HopTransport::Plaintext);
    assert_eq!(safety.route_verdict, SafetyVerdict::Fail);
    assert_eq!(safety.verdict, SafetyVerdict::Fail);
    Ok(())
}

#[test]
fn microsoft_smtp_and_esmtp_with_explicit_receiver_tls_are_recognized()
-> Result<(), AttachmentError> {
    let raw = concat!(
            "Received: from out.sender.example (out.sender.example [203.0.113.20])\r\n",
            "    by mx.protection.outlook.com with Microsoft SMTP Server (version=TLS1_2, cipher=TLS_ECDHE_RSA_WITH_AES_256_GCM_SHA384);\r\n",
            "    Mon, 30 Nov 2026 09:14:02 +0000\r\n",
            "Received: from app.sender.example (app.sender.example [198.51.100.20])\r\n",
            "    by out.sender.example with ESMTP (version=TLS1_3, cipher=TLS_AES_256_GCM_SHA384);\r\n",
            "    Mon, 30 Nov 2026 09:14:00 +0000\r\n",
            "From: Sender <hi@sender.example>\r\n",
            "To: alex@example.com\r\n",
            "Subject: Update\r\n\r\nBody.\r\n",
        )
        .as_bytes();

    let safety = inspect_safety(raw)?;
    assert_eq!(safety.hops.len(), 2);
    assert_eq!(safety.hops[0].transport, HopTransport::Tls13);
    assert_eq!(
        safety.hops[0].tls_detail.as_deref(),
        Some("ESMTP · TLSv1.3")
    );
    assert_eq!(safety.hops[1].transport, HopTransport::Tls12);
    assert_eq!(safety.hops[1].tls_detail.as_deref(), Some("TLSv1.2"));
    Ok(())
}

#[test]
fn multi_tenant_public_suffix_subdomains_never_align() {
    assert_ne!(
        registrable_domain("trusted-project.github.io"),
        registrable_domain("attacker-project.github.io")
    );
    assert!(!domains_aligned(
        "trusted-project.github.io",
        "attacker-project.github.io"
    ));
    assert!(!domains_aligned(
        "good.s3.amazonaws.com",
        "evil.s3.amazonaws.com"
    ));
    assert!(domains_aligned("mail.stripe.com", "stripe.com"));
}

#[test]
fn fake_arc_seal_and_list_id_cannot_weaken_spf_fail() -> Result<(), AttachmentError> {
    let raw = concat!(
        "Authentication-Results: in2-smtp.messagingengine.com;\r\n",
        "    spf=fail client-ip=198.51.100.99\r\n",
        "ARC-Seal: i=2; a=rsa-sha256; d=attacker.example; cv=pass; b=forged\r\n",
        "List-Id: Fake List <fake.attacker.example>\r\n",
        "From: Victim <ceo@company.example>\r\n",
        "To: alex@example.com\r\n",
        "Subject: Wire\r\n\r\nNow.\r\n",
    )
    .as_bytes();

    let safety = inspect_safety_with_trust(raw, &fastmail_trust())?;
    assert!(
        safety
            .checks
            .iter()
            .any(|c| c.id == "spf" && c.status == SafetyVerdict::Fail)
    );
    assert!(
        safety
            .checks
            .iter()
            .any(|c| c.id == "arc" && c.status == SafetyVerdict::Neutral)
    );
    assert_eq!(safety.verdict, SafetyVerdict::Fail);
    Ok(())
}

#[test]
fn forwarded_mail_with_prior_provider_auth_header_is_not_labeled_forged()
-> Result<(), AttachmentError> {
    let raw = concat!(
        "Return-Path: <design-guild-bounces@lists.example.org>\r\n",
        "Authentication-Results: in1-smtp.messagingengine.com;\r\n",
        "    dmarc=pass header.from=studio.example;\r\n",
        "    dkim=pass header.d=studio.example;\r\n",
        "    spf=fail smtp.mailfrom=design-guild-bounces@lists.example.org;\r\n",
        "    arc=pass (i=1)\r\n",
        "Received: from mx.lists.example.org (mx.lists.example.org [198.51.100.24])\r\n",
        "    by in1-smtp.messagingengine.com with ESMTPS (TLSv1.2);\r\n",
        "    Mon, 30 Nov 2026 08:42:02 +0000\r\n",
        "Authentication-Results: mx.lists.example.org; dmarc=pass; spf=pass\r\n",
        "List-Id: Design Guild <design-guild.lists.example.org>\r\n",
        "From: Nora Reed <nora@studio.example>\r\n",
        "To: design-guild@lists.example.org\r\n",
        "Subject: Notes\r\n\r\nHi.\r\n",
    )
    .as_bytes();

    let safety = inspect_safety_with_trust(raw, &fastmail_trust())?;
    assert_eq!(safety.verdict, SafetyVerdict::Warn);
    assert_eq!(safety.badge, "Caution · Forwarded");
    assert!(
        safety
            .raw_headers
            .iter()
            .any(|h| h.untrusted && h.value.contains("mx.lists.example.org"))
    );
    Ok(())
}

#[test]
fn aligned_passing_dkim_signature_is_preferred_over_earlier_failed_dkim()
-> Result<(), AttachmentError> {
    let raw = concat!(
        "Return-Path: <bounce@esp.example>\r\n",
        "Authentication-Results: in2-smtp.messagingengine.com;\r\n",
        "    dmarc=pass (p=reject) header.from=brand.example;\r\n",
        "    dkim=fail header.d=esp.example;\r\n",
        "    dkim=pass header.d=brand.example header.s=s1;\r\n",
        "    spf=pass smtp.mailfrom=bounce@esp.example\r\n",
        "From: Brand <hello@brand.example>\r\n",
        "To: alex@example.com\r\n",
        "Subject: Update\r\n\r\nNews.\r\n",
    )
    .as_bytes();

    let safety = inspect_safety_with_trust(raw, &fastmail_trust())?;
    assert!(safety.checks.iter().any(|c| {
        c.id == "dkim" && c.status == SafetyVerdict::Pass && c.tag.contains("d=brand.example")
    }));

    // SPF passed for unrelated `esp.example`, so DMARC must report DKIM
    // alignment only, not "both SPF and DKIM".
    assert!(safety.checks.iter().any(|c| {
        c.id == "dmarc"
            && c.detail.contains("aligned via DKIM")
            && !c.detail.contains("both SPF and DKIM")
    }));
    Ok(())
}

#[test]
fn punycode_and_display_name_impersonation_fail() -> Result<(), AttachmentError> {
    let raw = b"From: \"ceo@bank.example\" <attacker@evil.example>\r\n\
To: alex@example.com\r\n\
Subject: Wire transfer\r\n\r\nSend funds.\r\n";
    let safety = inspect_safety(raw)?;
    assert_eq!(safety.verdict, SafetyVerdict::Fail);
    assert!(
        safety
            .checks
            .iter()
            .any(|c| c.id == "lookalike" && c.status == SafetyVerdict::Fail)
    );

    let puny = b"From: Support <help@xn--pypal-4ve.example>\r\n\
To: alex@example.com\r\n\
Subject: Account\r\n\r\nCheck.\r\n";
    let safety_puny = inspect_safety(puny)?;
    assert_eq!(safety_puny.verdict, SafetyVerdict::Fail);
    assert!(
        safety_puny
            .checks
            .iter()
            .any(|c| c.id == "lookalike" && c.tag.contains("xn--"))
    );
    Ok(())
}

#[test]
fn minimal_local_message_is_honestly_neutral() -> Result<(), AttachmentError> {
    let raw = b"From: Alex <alex@example.com>\r\nTo: Nora <nora@example.com>\r\nSubject: Draft\r\n\r\nHi.\r\n";
    let safety = inspect_safety(raw)?;
    assert_eq!(safety.verdict, SafetyVerdict::Neutral);
    assert_eq!(safety.badge, "Unverified");
    assert!(safety.hops.is_empty());
    Ok(())
}
