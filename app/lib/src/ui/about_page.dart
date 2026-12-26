import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../localization.dart';
import '../models.dart';

/// Complete About screen with project info, repository link and GPLv3 license.
class AboutPage extends StatelessWidget {
  const AboutPage({super.key, this.engineVersion});

  final String? engineVersion;

  static const String repositoryUrl = 'https://github.com/whynbnb/stile';
  static const String licenseUrl = 'https://www.gnu.org/licenses/gpl-3.0.html';

  Future<void> _showLicense(BuildContext context) async {
    final l = context.strings;
    String text;
    try {
      text = await rootBundle.loadString('assets/LICENSE');
    } catch (_) {
      text = l.licenseLoadFailed;
    }
    if (!context.mounted) return;
    await showDialog<void>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text('GPLv3'),
        content: SizedBox(
          width: double.maxFinite,
          height: 420,
          child: SingleChildScrollView(
            child: SelectableText(
              text,
              style: const TextStyle(fontFamily: 'monospace', fontSize: 11),
            ),
          ),
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: Text(l.close),
          ),
        ],
      ),
    );
  }

  Future<void> _copyRepository(BuildContext context) async {
    final l = context.strings;
    await Clipboard.setData(const ClipboardData(text: repositoryUrl));
    if (!context.mounted) return;
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(SnackBar(content: Text(l.linkCopied)));
  }

  @override
  Widget build(BuildContext context) {
    final l = context.strings;
    final theme = Theme.of(context);
    final scheme = theme.colorScheme;
    final engine = engineVersion;

    final header = Column(
      children: [
        Image.asset('assets/app_icon.png', width: 96, height: 96),
        const SizedBox(height: 12),
        Text(
          'Stile',
          style: theme.textTheme.headlineMedium?.copyWith(fontWeight: FontWeight.w600),
        ),
        const SizedBox(height: 4),
        Text(l.appTagline, style: theme.textTheme.bodyMedium),
        const SizedBox(height: 4),
        Text('v$kAppVersion', style: theme.textTheme.labelMedium),
      ],
    );

    final descriptionCard = Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Text(l.appDescription),
      ),
    );

    final infoCard = Card(
      child: Column(
        children: [
          ListTile(
            leading: const Icon(Icons.info_outline),
            title: Text(l.versionLabel),
            subtitle: Text('v$kAppVersion'),
          ),
          if (engine != null && engine.isNotEmpty && engine != kAppVersion)
            ListTile(
              leading: const Icon(Icons.memory),
              title: Text(l.engineVersionLabel),
              subtitle: Text(engine),
            ),
          ListTile(
            leading: const Icon(Icons.devices),
            title: Text(l.techStack),
          ),
          ListTile(
            leading: const Icon(Icons.code),
            title: Text(l.repository),
            subtitle: SelectableText(repositoryUrl),
            trailing: IconButton(
              tooltip: l.copyLink,
              icon: const Icon(Icons.copy),
              onPressed: () => _copyRepository(context),
            ),
          ),
          ListTile(
            leading: const Icon(Icons.balance),
            title: Text(l.license),
            subtitle: Text(l.licenseName),
            trailing: TextButton(
              onPressed: () => _showLicense(context),
              child: Text(l.viewLicense),
            ),
          ),
        ],
      ),
    );

    final licenseCard = Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(l.license, style: theme.textTheme.titleMedium),
            const SizedBox(height: 8),
            Text(l.openSourceStatement),
            const SizedBox(height: 8),
            SelectableText(
              licenseUrl,
              style: theme.textTheme.bodySmall?.copyWith(color: scheme.primary),
            ),
          ],
        ),
      ),
    );

    final creditsCard = Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(l.credits, style: theme.textTheme.titleMedium),
            const SizedBox(height: 8),
            Text(l.vibeCodingCredit),
            const SizedBox(height: 8),
            Text(l.copyright, style: theme.textTheme.bodySmall),
          ],
        ),
      ),
    );

    return Scaffold(
      appBar: AppBar(title: Text(l.aboutStile)),
      body: SafeArea(
        child: LayoutBuilder(
          builder: (context, constraints) {
            final wide = constraints.maxWidth >= 840;
            final padding = constraints.maxWidth >= 1200 ? 24.0 : 16.0;
            if (!wide) {
              return ListView(
                padding: EdgeInsets.all(padding),
                children: [
                  header,
                  const SizedBox(height: 20),
                  descriptionCard,
                  const SizedBox(height: 12),
                  infoCard,
                  const SizedBox(height: 12),
                  licenseCard,
                  const SizedBox(height: 12),
                  creditsCard,
                ],
              );
            }
            return Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 1080),
                child: SingleChildScrollView(
                  padding: EdgeInsets.all(padding),
                  child: Row(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Expanded(
                        flex: 4,
                        child: Column(
                          children: [
                            header,
                            const SizedBox(height: 20),
                            descriptionCard,
                            const SizedBox(height: 12),
                            licenseCard,
                            const SizedBox(height: 12),
                            creditsCard,
                          ],
                        ),
                      ),
                      const SizedBox(width: 16),
                      Expanded(flex: 5, child: infoCard),
                    ],
                  ),
                ),
              ),
            );
          },
        ),
      ),
    );
  }
}
