import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';

import 'package:protodactyl_flutter/protodactyl_flutter.dart';

import 'support.dart';

void main() {
  testWidgets('keyed_button_has_bounds_and_style', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          FilledButton(
            key: const ValueKey('submit'),
            onPressed: () {},
            style: FilledButton.styleFrom(
              backgroundColor: const Color(0xFF2563EB),
              foregroundColor: const Color(0xFFFFFFFF),
              fixedSize: const Size(200, 48),
              shape: RoundedRectangleBorder(
                borderRadius: BorderRadius.circular(12),
              ),
            ),
            child: const Text('Submit'),
          ),
        ],
      ),
    );
    final submit = byId(elements, 'submit');
    expect(submit.bounds, [0, 0, 200, 48]);
    expect(submit.role, 'button');
    expect(submit.nativeType, 'FilledButton');
    expect(submit.text, 'Submit');
    expect(submit.style['background'], '#2563EB');
    expect(submit.style['color'], '#FFFFFF');
    expect(submit.style['radius'], 12);
    expect(submit.style['fontSize'], 14);
    expect(submit.styleSource, 'exact');
    expect(submit.children, isEmpty);
  });

  testWidgets('text_style_is_exact', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: const [
          Text(
            'Hello',
            key: ValueKey('hello'),
            style: TextStyle(
              color: Color(0xFF111827),
              fontSize: 18,
              fontWeight: FontWeight.w600,
              fontFamily: 'Inter',
              height: 1.5,
            ),
          ),
          Text(
            'Faded',
            key: ValueKey('faded'),
            style: TextStyle(color: Color(0x80111827), fontSize: 12),
          ),
        ],
      ),
    );
    final hello = byId(elements, 'hello');
    expect(hello.text, 'Hello');
    expect(hello.role, 'none');
    expect(hello.nativeType, 'Text');
    expect(hello.style['color'], '#111827');
    expect(hello.style['fontSize'], 18);
    expect(hello.style['fontWeight'], isA<int>());
    expect(hello.style['fontWeight'], 600);
    expect(hello.style['fontFamily'], 'Inter');
    expect(hello.style['lineHeight'], 27);
    expect(hello.styleSource, 'exact');
    expect(byId(elements, 'faded').style['color'], '#11182780');
  });

  testWidgets('heading_role_from_semantics_header', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(header: true, child: const Text('Title')),
          const Text('Body'),
        ],
      ),
    );
    final texts = flatten(elements).where((e) => e.nativeType == 'Text');
    expect(texts.firstWhere((e) => e.text == 'Title').role, 'heading');
    expect(texts.firstWhere((e) => e.text == 'Body').role, 'none');
  });

  testWidgets('semantics_identifier_is_an_id', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(identifier: 'card-title', child: const Text('Welcome')),
          const SizedBox(key: ValueKey('protodactyl:raw'), width: 10, height: 10),
        ],
      ),
    );
    final title = byId(elements, 'card-title');
    expect(title.text, 'Welcome');
    expect(title.bounds.length, 4);
    expect(flatten(elements).where((e) => e.text == 'Welcome').length, 1);
    expect(byId(elements, 'protodactyl:raw').bounds, [0, 20, 10, 10]);
  });

  testWidgets('keyed_gesture_detector_reads_child_decoration', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          GestureDetector(
            key: const ValueKey('tap'),
            onTap: () {},
            child: Container(
              width: 200,
              height: 48,
              decoration: BoxDecoration(
                color: const Color(0xFF2563EB),
                borderRadius: BorderRadius.circular(8),
              ),
            ),
          ),
        ],
      ),
    );
    final tap = byId(elements, 'tap');
    expect(tap.bounds, [0, 0, 200, 48]);
    expect(tap.style['background'], '#2563EB');
    expect(tap.style['radius'], 8);
    expect(tap.styleSource, 'exact');
    expect(tap.children, isEmpty);
  });

  testWidgets('decoration_border_and_shadow', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            key: const ValueKey('card'),
            width: 100,
            height: 60,
            decoration: BoxDecoration(
              color: const Color(0xFFFFFFFF),
              border: Border.all(color: const Color(0xFFE5E7EB), width: 2),
              borderRadius: BorderRadius.circular(16),
              boxShadow: const [BoxShadow(blurRadius: 4)],
            ),
          ),
        ],
      ),
    );
    final card = byId(elements, 'card');
    expect(card.style['background'], '#FFFFFF');
    expect(card.style['borderColor'], '#E5E7EB');
    expect(card.style['borderWidth'], 2);
    expect(card.style['radius'], 16);
    expect(card.style['shadow'], true);
  });

  testWidgets('material_style', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Material(
            key: const ValueKey('sheet'),
            color: const Color(0xFFF3F4F6),
            elevation: 4,
            borderRadius: BorderRadius.circular(20),
            child: const SizedBox(width: 120, height: 80),
          ),
        ],
      ),
    );
    final sheet = byId(elements, 'sheet');
    expect(sheet.style['background'], '#F3F4F6');
    expect(sheet.style['radius'], 20);
    expect(sheet.style['shadow'], true);
  });

  testWidgets('roles_for_controls', (tester) async {
    final controller = TextEditingController(text: 'typed');
    addTearDown(controller.dispose);
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Switch(
            key: const ValueKey('sw'),
            value: true,
            onChanged: (_) {},
          ),
          Checkbox(
            key: const ValueKey('cb'),
            value: false,
            onChanged: (_) {},
          ),
          SizedBox(
            width: 200,
            child: TextField(
              key: const ValueKey('field'),
              controller: controller,
            ),
          ),
          const Tab(key: ValueKey('tab'), text: 'Home'),
        ],
      ),
    );
    expect(byId(elements, 'sw').role, 'switch');
    expect(byId(elements, 'cb').role, 'checkbox');
    final field = byId(elements, 'field');
    expect(field.role, 'textfield');
    expect(field.text, 'typed');
    final tab = byId(elements, 'tab');
    expect(tab.role, 'tab');
    expect(tab.text, 'Home');
  });

  testWidgets('hidden_elements_marked', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: const [
          Opacity(
            opacity: 0,
            child: Text('ghost', key: ValueKey('ghost')),
          ),
          Offstage(
            child: SizedBox(key: ValueKey('off'), width: 10, height: 10),
          ),
          Visibility(
            visible: false,
            maintainState: true,
            child: Text('v', key: ValueKey('vis')),
          ),
          Opacity(opacity: 0, child: Text('unkeyed hidden')),
          Text('shown', key: ValueKey('shown')),
        ],
      ),
    );
    expect(byId(elements, 'ghost').visible, false);
    expect(byId(elements, 'off').visible, false);
    expect(byId(elements, 'vis').visible, false);
    expect(byId(elements, 'shown').visible, true);
    expect(flatten(elements).where((e) => e.text == 'unkeyed hidden'), isEmpty);
    expect(byId(elements, 'ghost').toJson()['visible'], false);
    expect(byId(elements, 'shown').toJson().containsKey('visible'), false);
  });

  testWidgets('icon_has_no_glyph_text', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: const [
          Icon(
            Icons.home,
            key: ValueKey('home'),
            size: 24,
            color: Color(0xFF111827),
          ),
        ],
      ),
    );
    final home = byId(elements, 'home');
    expect(home.role, 'image');
    expect(home.nativeType, 'Icon');
    expect(home.text, isNull);
    expect(home.children, isEmpty);
    expect(home.bounds, [0, 0, 24, 24]);
    expect(home.style['color'], '#111827');
  });

  testWidgets('text_is_not_duplicated', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: const [Text('Alpha'), Text('Beta')],
      ),
    );
    final all = flatten(elements);
    expect(all.where((e) => e.text == 'Alpha').length, 1);
    expect(all.where((e) => e.text == 'Beta').length, 1);
    expect(all.where((e) => e.nativeType == 'RichText'), isEmpty);
  });

  testWidgets('button_chain_is_one_element', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          ElevatedButton(
            key: const ValueKey('go'),
            onPressed: () {},
            style: ElevatedButton.styleFrom(fixedSize: const Size(120, 40)),
            child: const Text('Go'),
          ),
        ],
      ),
    );
    final same = flatten(elements).where(
      (e) => e.bounds[2] == 120 && e.bounds[3] == 40,
    );
    expect(same.length, 1);
    expect(same.single.id, 'go');
    expect(same.single.bounds, [0, 4, 120, 40]);
    final types = flatten(elements).map((e) => e.nativeType).toSet();
    expect(types.intersection({'InkWell', 'DecoratedBox', 'RichText'}), isEmpty);
  });

  testWidgets('bounds_always_four_numbers', (tester) async {
    final elements = await walkWidget(
      tester,
      ListView(
        children: [
          for (var i = 0; i < 40; i++)
            SizedBox(
              key: ValueKey('row-$i'),
              height: 100,
              child: Text('row $i'),
            ),
        ],
      ),
    );
    final all = flatten(elements).toList();
    expect(all, isNotEmpty);
    for (final element in all) {
      expect(element.bounds.length, 4);
      expect(element.bounds.every((v) => v.isFinite), true);
    }
    expect(all.any((e) => e.id == 'row-0'), true);
    expect(all.any((e) => e.id == 'row-39'), false);
  });

  testWidgets('bounds_use_transform', (tester) async {
    final elements = await walkWidget(
      tester,
      Align(
        alignment: Alignment.topLeft,
        child: Transform.scale(
          scale: 0.5,
          alignment: Alignment.topLeft,
          child: const SizedBox(key: ValueKey('t'), width: 200, height: 100),
        ),
      ),
    );
    expect(byId(elements, 't').bounds, [0, 0, 100, 50]);
  });

  testWidgets('list_cache_rows_off_screen_are_not_emitted', (tester) async {
    final elements = await walkWidget(
      tester,
      ListView(
        children: [
          for (var i = 0; i < 40; i++)
            SizedBox(key: ValueKey('row-$i'), height: 100),
        ],
      ),
    );
    expect(find.byKey(const ValueKey('row-10'), skipOffstage: false),
        findsOneWidget);
    expect(flatten(elements).any((e) => e.id == 'row-10'), false);
    expect(byId(elements, 'row-9').bounds, [0, 900, 412, 100]);
  });

  testWidgets('scroll_column_rows_off_screen_are_not_emitted', (tester) async {
    final elements = await walkWidget(
      tester,
      SingleChildScrollView(
        child: Column(
          children: [
            for (var i = 0; i < 14; i++)
              SizedBox(key: ValueKey('r-$i'), height: 100, width: 100),
          ],
        ),
      ),
    );
    expect(flatten(elements).any((e) => e.id == 'r-9'), true);
    expect(flatten(elements).any((e) => e.id == 'r-10'), false);
    expect(flatten(elements).any((e) => e.id == 'r-13'), false);
  });

  testWidgets('second_page_is_not_emitted', (tester) async {
    final elements = await walkWidget(
      tester,
      PageView(
        allowImplicitScrolling: true,
        children: const [
          SizedBox.expand(key: ValueKey('p1')),
          SizedBox.expand(key: ValueKey('p2')),
        ],
      ),
    );
    expect(find.byKey(const ValueKey('p2'), skipOffstage: false),
        findsOneWidget);
    expect(flatten(elements).any((e) => e.id == 'p1'), true);
    expect(flatten(elements).any((e) => e.id == 'p2'), false);
  });

  testWidgets('offstage_and_replaced_visibility', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: const [
          Offstage(child: Text('quiet')),
          Visibility(visible: false, child: Text('gone', key: ValueKey('gone'))),
          Text('here', key: ValueKey('here')),
        ],
      ),
    );
    expect(flatten(elements).any((e) => e.text == 'quiet'), false);
    expect(flatten(elements).any((e) => e.id == 'gone'), false);
    expect(byId(elements, 'here').visible, true);
  });

  for (final height in [40.0, 48.0]) {
    testWidgets('semantics_wrapped_button_${height.toInt()}', (tester) async {
      final elements = await walkWidget(
        tester,
        Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Semantics(
              identifier: 'submit',
              child: ElevatedButton(
                onPressed: () {},
                style: ElevatedButton.styleFrom(
                  backgroundColor: const Color(0xFF2563EB),
                  fixedSize: Size(120, height),
                ),
                child: const Text('Go'),
              ),
            ),
          ],
        ),
      );
      final inScreen = flatten(elements).where((e) => e.bounds[2] == 120);
      expect(inScreen.length, 1);
      final submit = byId(elements, 'submit');
      expect(submit.role, 'button');
      expect(submit.nativeType, 'ElevatedButton');
      expect(submit.text, 'Go');
      expect(submit.style['background'], '#2563EB');
      expect(submit.bounds, [0, height == 40 ? 4 : 0, 120, height]);
      expect(submit.children, isEmpty);
    });
  }

  testWidgets('keyed_row_does_not_borrow_chip_style', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Row(
            key: const ValueKey('row'),
            children: [
              Container(
                width: 20,
                height: 20,
                decoration: const BoxDecoration(color: Color(0xFFFF0000)),
              ),
            ],
          ),
        ],
      ),
    );
    final row = byId(elements, 'row');
    expect(row.style['background'], isNull);
    expect(row.children.length, 1);
    expect(row.children.single.style['background'], '#FF0000');
    expect(row.children.single.bounds, [0, 0, 20, 20]);
  });

  testWidgets('keyed_container_with_margin_has_no_duplicate', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Container(
            key: const ValueKey('boxed'),
            margin: const EdgeInsets.all(8),
            width: 100,
            height: 50,
            decoration: const BoxDecoration(color: Color(0xFF00FF00)),
          ),
        ],
      ),
    );
    final boxed = byId(elements, 'boxed');
    expect(boxed.style['background'], '#00FF00');
    expect(boxed.bounds, [8, 8, 100, 50]);
    expect(boxed.children, isEmpty);
    expect(flatten(elements).where((e) => e.nativeType == 'DecoratedBox'),
        isEmpty);
  });

  testWidgets('header_flag_applies_to_the_title_only', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Semantics(
            header: true,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: const [Text('Title'), Text('Subtitle')],
            ),
          ),
          const Text('Elsewhere'),
        ],
      ),
    );
    String roleOf(String text) =>
        flatten(elements).firstWhere((e) => e.text == text).role;
    expect(roleOf('Title'), 'heading');
    expect(roleOf('Subtitle'), 'none');
    expect(roleOf('Elsewhere'), 'none');
  });

  testWidgets('icon_button_text_is_the_label', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          ElevatedButton.icon(
            key: const ValueKey('with-icon'),
            onPressed: () {},
            icon: const Icon(Icons.add),
            label: const Text('Label'),
          ),
        ],
      ),
    );
    final button = byId(elements, 'with-icon');
    expect(button.text, 'Label');
    expect(button.children.map((e) => e.role), ['image']);
  });

  testWidgets('theme_wrappers_are_not_buttons', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          TextButtonTheme(
            data: const TextButtonThemeData(),
            child: TextButton(onPressed: () {}, child: const Text('Plain')),
          ),
        ],
      ),
    );
    final types = flatten(elements).map((e) => e.nativeType);
    expect(types, isNot(contains('TextButtonTheme')));
    expect(flatten(elements).where((e) => e.role == 'button').length, 1);
  });

  testWidgets('package_font_prefix_is_stripped', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: const [
          Text(
            'Pkg',
            key: ValueKey('pkg'),
            style: TextStyle(fontFamily: 'Inter', package: 'my_fonts'),
          ),
        ],
      ),
    );
    expect(byId(elements, 'pkg').style['fontFamily'], 'Inter');
  });

  testWidgets('font_family_reports_the_first_loaded_family', (tester) async {
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: const [
          Text(
            'a',
            key: ValueKey('google'),
            style: TextStyle(
              fontFamily: 'Inter_regular',
              fontFamilyFallback: ['Inter'],
            ),
          ),
          Text(
            'b',
            key: ValueKey('plain'),
            style: TextStyle(fontFamily: 'Inter'),
          ),
          Text(
            'c',
            key: ValueKey('suffix'),
            style: TextStyle(fontFamily: 'Inter_700'),
          ),
          Text(
            'd',
            key: ValueKey('none'),
            style: TextStyle(
              fontFamily: 'Gone_regular',
              fontFamilyFallback: ['Other'],
            ),
          ),
          Text(
            'e',
            key: ValueKey('second'),
            style: TextStyle(
              fontFamily: 'Gone',
              fontFamilyFallback: ['Other', 'Inter'],
            ),
          ),
        ],
      ),
      loadedFonts: {'Inter'},
    );
    expect(byId(elements, 'google').style['fontFamily'], 'Inter');
    expect(byId(elements, 'plain').style['fontFamily'], 'Inter');
    expect(byId(elements, 'suffix').style['fontFamily'], 'Inter');
    expect(byId(elements, 'none').style['fontFamily'], 'Gone_regular');
    expect(byId(elements, 'second').style['fontFamily'], 'Inter');
  });

  testWidgets('text_field_decoration_is_captured', (tester) async {
    final controller = TextEditingController(text: 'me@example.com');
    addTearDown(controller.dispose);
    final elements = await walkWidget(
      tester,
      Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          SizedBox(
            width: 300,
            child: TextField(
              key: const ValueKey('email'),
              controller: controller,
              decoration: InputDecoration(
                labelText: 'Email',
                errorText: 'Enter a valid email',
                filled: true,
                fillColor: const Color(0xFFF1F5F9),
                border: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(10),
                ),
                errorBorder: OutlineInputBorder(
                  borderRadius: BorderRadius.circular(10),
                  borderSide: const BorderSide(
                    color: Color(0xFFDC2626),
                    width: 2,
                  ),
                ),
              ),
            ),
          ),
          SizedBox(
            width: 300,
            child: TextField(
              key: const ValueKey('search'),
              decoration: const InputDecoration(hintText: 'Search here'),
            ),
          ),
        ],
      ),
    );
    final field = byId(elements, 'email');
    expect(field.role, 'textfield');
    expect(field.text, 'me@example.com');
    expect(field.style['background'], '#F1F5F9');
    expect(field.style['borderColor'], '#DC2626');
    expect(field.style['borderWidth'], 2);
    expect(field.style['radius'], 10);
    final texts = flatten(elements).map((e) => e.text).toList();
    expect(texts.where((t) => t == 'Email').length, 1);
    expect(texts.where((t) => t == 'Enter a valid email').length, 1);
    expect(texts.where((t) => t == 'me@example.com').length, 1);
    expect(texts.where((t) => t == 'Search here').length, 1);
    final label = flatten(field.children).firstWhere((e) => e.text == 'Email');
    expect(label.role, 'none');
    expect(label.bounds.every((v) => v.isFinite), isTrue);
    expect(flatten(elements).where((e) => e.role == 'textfield').length, 2);
  });

  for (final scenario in [
    (name: 'theme_outline', error: null, explicit: false),
    (name: 'theme_error', error: 'Required', explicit: false),
    (name: 'explicit_error_border', error: 'Required', explicit: true),
  ]) {
    testWidgets('text_field_border_${scenario.name}_matches_the_paint', (tester) async {
      tester.view.physicalSize = const Size(412, 915);
      tester.view.devicePixelRatio = 1.0;
      addTearDown(tester.view.reset);
      final key = GlobalKey();
      await tester.pumpWidget(
        RepaintBoundary(
          key: key,
          child: MaterialApp(
            home: Scaffold(
              body: Align(
                alignment: Alignment.topLeft,
                child: SizedBox(
                  width: 300,
                  child: TextField(
                    key: const ValueKey('f'),
                    decoration: InputDecoration(
                      labelText: 'Name',
                      errorText: scenario.error,
                      border: OutlineInputBorder(
                        borderRadius: BorderRadius.circular(12),
                      ),
                      errorBorder: scenario.explicit
                          ? OutlineInputBorder(
                              borderRadius: BorderRadius.circular(12),
                              borderSide: const BorderSide(
                                color: Color(0xFF0000FF),
                                width: 2,
                              ),
                            )
                          : null,
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
      await tester.pump();
      final elements = walkElements(tester.element(find.byType(MaterialApp)));
      final style = byId(elements, 'f').style;
      final boundary = tester.renderObject<RenderRepaintBoundary>(find.byKey(key));
      final rect = tester.getRect(find.byKey(const ValueKey('f')));
      final data = (await tester.runAsync(() async {
        final image = await boundary.toImage();
        final bytes = await image.toByteData(format: ui.ImageByteFormat.rawRgba);
        return (bytes!, image.width);
      }))!;
      final y = (rect.top + 28).round();
      final index = (y * data.$2 + rect.left.round()) * 4;
      final painted = [for (var i = 0; i < 3; i++) data.$1.getUint8(index + i)];
      final hex = '#${painted.map((v) => v.toRadixString(16).padLeft(2, '0')).join().toUpperCase()}';
      expect(style['borderColor'], hex);
      expect(style['borderWidth'], scenario.explicit ? 2 : 1);
    });
  }
}
