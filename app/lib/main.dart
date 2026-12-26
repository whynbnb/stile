import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import 'src/app_preferences.dart';
import 'src/engine.dart';
import 'src/localization.dart';
import 'src/ui/home_page.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final preferences = AppPreferences();
  await preferences.load();
  runApp(StileApp(preferences: preferences));
}

class StileApp extends StatefulWidget {
  const StileApp({super.key, required this.preferences});

  final AppPreferences preferences;

  @override
  State<StileApp> createState() => _StileAppState();
}

class _StileAppState extends State<StileApp> {
  late final EngineController _controller;

  @override
  void initState() {
    super.initState();
    _controller = EngineController();
    unawaited(_controller.load());
  }

  @override
  void dispose() {
    _controller.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: widget.preferences,
      builder: (context, _) {
        return MaterialApp(
          title: 'Stile',
          debugShowCheckedModeBanner: false,
          themeMode: widget.preferences.themeMode,
          theme: ThemeData(
            colorSchemeSeed: const Color(0xFF4F46E5),
            useMaterial3: true,
          ),
          darkTheme: ThemeData(
            colorSchemeSeed: const Color(0xFF4F46E5),
            brightness: Brightness.dark,
            useMaterial3: true,
          ),
          locale: widget.preferences.language.locale,
          supportedLocales: const [Locale('en'), Locale('zh')],
          localizationsDelegates: const [
            AppStringsDelegate(),
            GlobalMaterialLocalizations.delegate,
            GlobalWidgetsLocalizations.delegate,
            GlobalCupertinoLocalizations.delegate,
          ],
          localeResolutionCallback: (locale, supportedLocales) {
            if (locale != null && locale.languageCode == 'zh') {
              return const Locale('zh');
            }
            return const Locale('en');
          },
          home: HomePage(
            controller: _controller,
            preferences: widget.preferences,
          ),
        );
      },
    );
  }
}
