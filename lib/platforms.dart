import 'package:flutter/material.dart';

/// A short-video site shown in its own WebView.
enum Source {
  tiktok(
    'TikTok',
    Color(0xFF25F4EE),
    'https://www.tiktok.com/foryou',
    'https://www.tiktok.com/login',
  ),
  reels(
    'Reels',
    Color(0xFFE1306C),
    'https://www.instagram.com/reels/',
    'https://www.instagram.com/accounts/login/',
  ),
  shorts(
    'Shorts',
    Color(0xFFFF3B30),
    'https://m.youtube.com/shorts',
    'https://accounts.google.com/ServiceLogin?service=youtube'
        '&continue=https%3A%2F%2Fm.youtube.com%2Fshorts',
  );

  const Source(this.label, this.color, this.feedUrl, this.loginUrl);

  final String label;
  final Color color;
  final String feedUrl;
  final String loginUrl;
}
