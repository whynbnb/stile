import 'package:flutter/material.dart';

import '../app_preferences.dart';
import '../localization.dart';
import 'about_page.dart';

/// Settings screen opened from the AppBar; deliberately not a tab.
class SettingsPage extends StatelessWidget {
  const SettingsPage({super.key, required this.preferences, this.engineVersion});

  final AppPreferences preferences;
  final String? engineVersion;

  @override
  Widget build(BuildContext context) {
    final l = context.strings;
    return Scaffold(
      appBar: AppBar(title: Text(l.settings)),
      body: SafeArea(
        child: ListenableBuilder(
          listenable: preferences,
          builder: (context, _) {
            return LayoutBuilder(
              builder: (context, constraints) {
                final wide = constraints.maxWidth >= 840;
                final padding = constraints.maxWidth >= 1200 ? 24.0 : 16.0;
                final content = <Widget>[
                  Card(
                    child: Padding(
                      padding: const EdgeInsets.all(16),
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(l.theme, style: Theme.of(context).textTheme.titleMedium),
                          const SizedBox(height: 12),
                          Wrap(
                            spacing: 8,
                            runSpacing: 8,
                            children: [
                              SegmentedButton<ThemeMode>(
                                showSelectedIcon: false,
                                segments: [
                                  ButtonSegment(
                                    value: ThemeMode.system,
                                    icon: const Icon(Icons.brightness_auto),
                                    label: Text(l.themeSystem),
                                  ),
                                  ButtonSegment(
                                    value: ThemeMode.dark,
                                    icon: const Icon(Icons.dark_mode),
                                    label: Text(l.themeDark),
                                  ),
                                  ButtonSegment(
                                    value: ThemeMode.light,
                                    icon: const Icon(Icons.light_mode),
                                    label: Text(l.themeLight),
                                  ),
                                ],
                                selected: {preferences.themeMode},
                                onSelectionChanged: (value) {
                                  preferences.setThemeMode(value.first);
                                },
                              ),
                            ],
                          ),
                          const SizedBox(height: 24),
                          Text(l.language, style: Theme.of(context).textTheme.titleMedium),
                          const SizedBox(height: 12),
                          Wrap(
                            spacing: 8,
                            runSpacing: 8,
                            children: [
                              SegmentedButton<AppLanguage>(
                                showSelectedIcon: false,
                                segments: [
                                  ButtonSegment(
                                    value: AppLanguage.system,
                                    label: Text(l.languageSystem),
                                  ),
                                  ButtonSegment(
                                    value: AppLanguage.zh,
                                    label: Text(l.languageChinese),
                                  ),
                                  ButtonSegment(
                                    value: AppLanguage.en,
                                    label: Text(l.languageEnglish),
                                  ),
                                ],
                                selected: {preferences.language},
                                onSelectionChanged: (value) {
                                  preferences.setLanguage(value.first);
                                },
                              ),
                            ],
                          ),
                        ],
                      ),
                    ),
                  ),
                  const SizedBox(height: 12),
                  Card(
                    child: ListTile(
                      leading: const Icon(Icons.info_outline),
                      title: Text(l.aboutStile),
                      subtitle: Text(l.about),
                      trailing: const Icon(Icons.chevron_right),
                      onTap: () {
                        Navigator.of(context).push(
                          MaterialPageRoute<void>(
                            builder: (_) => AboutPage(engineVersion: engineVersion),
                          ),
                        );
                      },
                    ),
                  ),
                ];

                if (!wide) {
                  return ListView(
                    padding: EdgeInsets.all(padding),
                    children: content,
                  );
                }

                return Center(
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 760),
                    child: ListView(
                      padding: EdgeInsets.all(padding),
                      children: content,
                    ),
                  ),
                );
              },
            );
          },
        ),
      ),
    );
  }
}
