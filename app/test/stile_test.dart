import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:stile/src/app_preferences.dart';
import 'package:stile/src/localization.dart';
import 'package:stile/src/models.dart';
import 'package:stile/src/ui/about_page.dart';
import 'package:stile/src/ui/settings_page.dart';

void main() {
  test('settings serialise to the engine JSON schema', () {
    final s = AppSettings(
      proxyKind: ProxyKind.socks5,
      server: 'proxy.example.com',
      port: 1080,
      username: 'bob',
      password: 'secret',
      dnsMode: DnsMode.fakeIp,
      mtu: 1400,
      bypass: '192.168.0.0/16\n10.0.0.0/8',
    );

    final json = jsonDecode(s.encode()) as Map<String, dynamic>;
    expect(json['proxy']['kind'], 'socks5');
    expect(json['proxy']['server'], 'proxy.example.com');
    expect(json['proxy']['port'], 1080);
    expect(json['proxy']['username'], 'bob');
    expect(json['dns']['mode'], 'fake_ip');
    expect(json['tun']['mtu'], 1400);
    expect(json['route']['bypass'], ['192.168.0.0/16', '10.0.0.0/8']);
  });

  test('android override disables route management', () {
    final s = AppSettings();
    final json = jsonDecode(s.encode(overrideRouteManagement: false)) as Map<String, dynamic>;
    expect(json['route']['manage'], false);
  });

  test('normalises a pasted proxy URL', () {
    final s = AppSettings(server: 'socks5://bob:secret@192.168.31.101:19998');
    s.normalizeProxy();
    expect(s.proxyKind, ProxyKind.socks5);
    expect(s.server, '192.168.31.101');
    expect(s.port, 19998);
    expect(s.username, 'bob');
    expect(s.password, 'secret');
  });

  test('normalises http host:port', () {
    final s = AppSettings(server: 'http://proxy.example.com:3128');
    s.normalizeProxy();
    expect(s.proxyKind, ProxyKind.http);
    expect(s.server, 'proxy.example.com');
    expect(s.port, 3128);
  });

  test('normalises bracketed IPv6', () {
    final s = AppSettings(server: 'socks5://[2001:db8::1]:1080');
    s.normalizeProxy();
    expect(s.server, '2001:db8::1');
    expect(s.port, 1080);
  });

  test('leaves a bare host untouched', () {
    final s = AppSettings(server: '192.168.31.101', port: 1080);
    s.normalizeProxy();
    expect(s.server, '192.168.31.101');
    expect(s.port, 1080);
  });

  testWidgets('about page shows repository and GPLv3 license', (tester) async {
    await tester.pumpWidget(MaterialApp(
      locale: const Locale('en'),
      supportedLocales: const [Locale('en'), Locale('zh')],
      localizationsDelegates: const [
        AppStringsDelegate(),
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
      ],
      home: const AboutPage(engineVersion: '1.0.0'),
    ));
    await tester.pumpAndSettle();

    expect(find.text('Stile'), findsOneWidget);
    expect(find.text(AboutPage.repositoryUrl), findsOneWidget);
    expect(find.textContaining('GPLv3'), findsWidgets);
  });

  testWidgets('about page is localized in Chinese', (tester) async {
    await tester.pumpWidget(MaterialApp(
      locale: const Locale('zh'),
      supportedLocales: const [Locale('en'), Locale('zh')],
      localizationsDelegates: const [
        AppStringsDelegate(),
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
      ],
      home: const AboutPage(),
    ));
    await tester.pumpAndSettle();

    expect(find.text('关于 Stile'), findsOneWidget);
    expect(find.textContaining('GPLv3'), findsWidgets);
  });

  testWidgets('about and settings use wide layout in landscape', (tester) async {
    await tester.binding.setSurfaceSize(const Size(1280, 800));
    addTearDown(() => tester.binding.setSurfaceSize(null));

    await tester.pumpWidget(MaterialApp(
      locale: const Locale('en'),
      supportedLocales: const [Locale('en'), Locale('zh')],
      localizationsDelegates: const [
        AppStringsDelegate(),
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
      ],
      home: const AboutPage(engineVersion: '1.0.0'),
    ));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.byType(AboutPage), findsOneWidget);

    await tester.pumpWidget(MaterialApp(
      locale: const Locale('en'),
      supportedLocales: const [Locale('en'), Locale('zh')],
      localizationsDelegates: const [
        AppStringsDelegate(),
        GlobalMaterialLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
      ],
      home: SettingsPage(preferences: AppPreferences(), engineVersion: '1.0.0'),
    ));
    await tester.pumpAndSettle();
    expect(tester.takeException(), isNull);
    expect(find.text('About Stile'), findsOneWidget);
  });
}
