import 'dart:async';

import 'package:flutter/material.dart';

import 'src/engine.dart';
import 'src/ui/home_page.dart';

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(const StileApp());
}

class StileApp extends StatefulWidget {
  const StileApp({super.key});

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
    return MaterialApp(
      title: 'Stile',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        colorSchemeSeed: const Color(0xFF4F46E5),
        useMaterial3: true,
      ),
      darkTheme: ThemeData(
        colorSchemeSeed: const Color(0xFF4F46E5),
        brightness: Brightness.dark,
        useMaterial3: true,
      ),
      home: HomePage(controller: _controller),
    );
  }
}
