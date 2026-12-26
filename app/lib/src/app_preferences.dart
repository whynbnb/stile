import 'package:flutter/material.dart';
import 'package:shared_preferences/shared_preferences.dart';

/// User-selectable language, persisted as an enum name.
enum AppLanguage { system, zh, en }

extension AppLanguageX on AppLanguage {
  /// `null` means "follow the system locale".
  Locale? get locale => switch (this) {
        AppLanguage.system => null,
        AppLanguage.zh => const Locale('zh'),
        AppLanguage.en => const Locale('en'),
      };
}

/// App-wide appearance preferences (theme + language), persisted locally.
class AppPreferences extends ChangeNotifier {
  static const _themeKey = 'appearance.themeMode';
  static const _languageKey = 'appearance.language';

  ThemeMode themeMode = ThemeMode.system;
  AppLanguage language = AppLanguage.system;

  Future<void> load() async {
    try {
      final prefs = await SharedPreferences.getInstance();
      final theme = prefs.getString(_themeKey);
      themeMode = ThemeMode.values.firstWhere(
        (e) => e.name == theme,
        orElse: () => ThemeMode.system,
      );
      final lang = prefs.getString(_languageKey);
      language = AppLanguage.values.firstWhere(
        (e) => e.name == lang,
        orElse: () => AppLanguage.system,
      );
    } catch (_) {
      // Keep defaults if prefs are unavailable.
    }
    notifyListeners();
  }

  Future<void> setThemeMode(ThemeMode mode) async {
    if (themeMode == mode) return;
    themeMode = mode;
    notifyListeners();
    try {
      final prefs = await SharedPreferences.getInstance();
      await prefs.setString(_themeKey, mode.name);
    } catch (_) {}
  }

  Future<void> setLanguage(AppLanguage lang) async {
    if (language == lang) return;
    language = lang;
    notifyListeners();
    try {
      final prefs = await SharedPreferences.getInstance();
      await prefs.setString(_languageKey, lang.name);
    } catch (_) {}
  }
}
