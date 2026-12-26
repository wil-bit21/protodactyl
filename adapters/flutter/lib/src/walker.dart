import 'dart:math' as math;

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import 'capture_json.dart';

enum _Kind {
  text,
  icon,
  image,
  textfield,
  switchControl,
  checkbox,
  tab,
  button,
  inkwell,
  material,
  decorated,
}

const _leafKinds = {
  _Kind.text,
  _Kind.icon,
  _Kind.image,
  _Kind.switchControl,
  _Kind.checkbox,
};

const _chainKinds = {
  _Kind.button,
  _Kind.inkwell,
  _Kind.material,
  _Kind.decorated,
};

const _textKeys = ['color', 'fontSize', 'lineHeight', 'fontWeight', 'fontFamily'];
const _boxKeys = ['background', 'radius', 'borderWidth', 'borderColor', 'shadow'];

final _buttonName = RegExp(
  r'^_?(Elevated|Filled|Outlined|Text|Icon|Material|Cupertino)Button(?!Theme)(?!\w*Child)\w*$',
);

const _chromeKinds = {_Kind.decorated, _Kind.material};

const _boxWrappers = {
  'Container',
  'Padding',
  'GestureDetector',
  'Semantics',
  'MergeSemantics',
};

class _Header {
  bool used = false;
}

List<CaptureElement> walkElements(
  Element root, {
  Size? viewport,
  Set<String>? loadedFonts,
}) {
  final out = <CaptureElement>[];
  var size = viewport;
  if (size == null) {
    final view = View.maybeOf(root);
    if (view != null) size = view.physicalSize / view.devicePixelRatio;
  }
  final walker = _Walker(size == null ? null : Offset.zero & size, loadedFonts);
  walker.visit(root, out, null, false, null);
  return out;
}

class _Walker {
  _Walker(this.viewport, this.loadedFonts);

  final Rect? viewport;
  final Set<String>? loadedFonts;
  final Set<Element> absorbed = {};
  final Expando<_Kind> kinds = Expando<_Kind>();

  void _absorbEditable(Element el) {
    void find(Element e) {
      if (e.widget is EditableText) {
        absorbed.add(e);
        return;
      }
      e.visitChildren(find);
    }

    el.visitChildren(find);
  }

  void visit(
    Element el,
    List<CaptureElement> into,
    CaptureElement? parent,
    bool hidden,
    _Header? header,
  ) {
    if (absorbed.contains(el)) return;
    final widget = el.widget;
    final name = _nameOf(widget);
    final hereHidden = hidden || _hides(widget);
    final nextHeader =
        widget is Semantics && widget.properties.header == true
            ? _Header()
            : header;
    final id = _idOf(widget);
    final kind = _kindOf(widget, name);
    var rect = _rectOf(el);

    void descend(List<CaptureElement> list, CaptureElement? owner) {
      el.visitChildren((child) {
        visit(child, list, owner, hereHidden, nextHeader);
      });
    }

    if (rect == null) {
      descend(into, parent);
      return;
    }
    if (hereHidden && id == null) {
      if (!_leafKinds.contains(kind)) descend(into, parent);
      return;
    }
    if (kind == _Kind.button) rect = _visualRect(el) ?? rect;
    final screen = viewport;
    if (screen != null && !rect.overlaps(screen)) {
      descend(into, parent);
      return;
    }

    final chainDup = id == null &&
        kind != null &&
        _chainKinds.contains(kind) &&
        parent != null &&
        _near(parent.bounds, rect) &&
        (kind != _Kind.button || kinds[parent] == _Kind.button);
    if (chainDup) {
      if (kind == _Kind.material || kind == _Kind.decorated) {
        _fill(parent.style, _chrome(el, rect), _boxKeys);
      }
      descend(into, parent);
      return;
    }

    var style = <String, Object?>{};
    String? text;
    var keep = id != null;
    switch (kind) {
      case _Kind.text:
        text = _squash(_paragraphText(el));
        style = _spanStyle(_paragraphSpan(el), loadedFonts);
        keep = keep || text != null;
      case _Kind.icon:
        final full = _spanStyle(_paragraphSpan(el), loadedFonts);
        style = {
          if (full['color'] != null) 'color': full['color'],
          if (full['fontSize'] != null) 'fontSize': full['fontSize'],
        };
        keep = true;
      case _Kind.image:
      case _Kind.switchControl:
      case _Kind.checkbox:
      case _Kind.tab:
      case _Kind.button:
      case _Kind.inkwell:
        keep = true;
      case _Kind.textfield:
        final editable = _findRender<RenderEditable>(el);
        style = _spanStyle(editable?.text, loadedFonts);
        style.addAll(_decoratorStyle(el));
        final typed = _editableText(el);
        text = typed == null || typed.isEmpty ? null : typed;
        keep = true;
      case _Kind.material:
      case _Kind.decorated:
        style = _chrome(el, rect);
        keep = keep || style.isNotEmpty;
      case null:
        break;
    }

    if (!keep) {
      if (!_leafKinds.contains(kind)) descend(into, parent);
      return;
    }

    if (kind == _Kind.button || kind == _Kind.tab) {
      final only = _soleText(el);
      if (only != null) {
        absorbed.add(only);
        text = _squash(_paragraphText(only));
        _fill(style, _spanStyle(_paragraphSpan(only), loadedFonts), _textKeys);
      }
    }

    var heading = false;
    if (kind != null && nextHeader != null) {
      heading = kind == _Kind.text && !nextHeader.used;
      nextHeader.used = true;
    }

    final element = CaptureElement(
      id: id,
      nativeType: name,
      role: heading ? 'heading' : _roleOf(kind),
      bounds: [rect.left, rect.top, rect.width, rect.height],
      text: text,
      style: style,
      visible: !hereHidden,
    );
    if (kind != null) kinds[element] = kind;
    into.add(element);

    if (kind == _Kind.textfield) {
      if (widget is! EditableText) {
        _absorbEditable(el);
        descend(element.children, element);
      }
    } else if (!_leafKinds.contains(kind)) {
      descend(element.children, element);
    }

    if (kind == null && id != null && element.children.length == 1) {
      final child = element.children.first;
      final childKind = kinds[child];
      final same = _near(child.bounds, rect);
      final inside = _inside(child.bounds, rect);
      final merge = child.id == null &&
          (same ||
              (inside &&
                  (childKind == _Kind.button ||
                      (_chromeKinds.contains(childKind) &&
                          _boxWrappers.contains(name)))));
      if (merge) {
        if (!_chromeKinds.contains(childKind)) element.nativeType = child.nativeType;
        if (element.role == 'none') element.role = child.role;
        element.text ??= child.text;
        _fill(element.style, child.style, child.style.keys);
        element.bounds = child.bounds;
        element.children = child.children;
        if (childKind != null) kinds[element] = childKind;
      }
    }

    element.styleSource = element.style.isEmpty ? 'none' : 'exact';
  }
}

String _nameOf(Widget widget) {
  final name = widget.runtimeType.toString();
  return name.startsWith('_') ? name.substring(1) : name;
}

bool _hides(Widget widget) {
  if (widget is Opacity) return widget.opacity == 0;
  if (widget is AnimatedOpacity) return widget.opacity == 0;
  if (widget is Offstage) return widget.offstage;
  if (widget is Visibility) return !widget.visible;
  return false;
}

String? _idOf(Widget widget) {
  final key = widget.key;
  if (key is ValueKey<String> && key.value.isNotEmpty) return key.value;
  if (widget is Semantics) {
    final identifier = widget.properties.identifier;
    if (identifier != null && identifier.isNotEmpty) return identifier;
  }
  return null;
}

_Kind? _kindOf(Widget widget, String name) {
  if (widget is Icon) return _Kind.icon;
  if (widget is Image) return _Kind.image;
  if (widget is Text || widget is RichText) return _Kind.text;
  if (widget is EditableText || name == 'TextField') return _Kind.textfield;
  if (name == 'Switch' || name == 'CupertinoSwitch') {
    return _Kind.switchControl;
  }
  if (name == 'Checkbox') return _Kind.checkbox;
  if (name == 'Tab') return _Kind.tab;
  if (_buttonName.hasMatch(name) || name == 'FloatingActionButton') {
    return _Kind.button;
  }
  if (name == 'InkWell') return _Kind.inkwell;
  if (name == 'Material') return _Kind.material;
  if (widget is DecoratedBox) return _Kind.decorated;
  return null;
}

String _roleOf(_Kind? kind) {
  switch (kind) {
    case _Kind.button:
      return 'button';
    case _Kind.textfield:
      return 'textfield';
    case _Kind.switchControl:
      return 'switch';
    case _Kind.checkbox:
      return 'checkbox';
    case _Kind.image:
    case _Kind.icon:
      return 'image';
    case _Kind.tab:
      return 'tab';
    default:
      return 'none';
  }
}

Rect? _rectOf(Element el) {
  final ro = el.renderObject;
  if (ro is! RenderBox || !ro.attached || !ro.hasSize) return null;
  return MatrixUtils.transformRect(ro.getTransformTo(null), Offset.zero & ro.size);
}

bool _near(List<double> bounds, Rect rect) {
  return (bounds[0] - rect.left).abs() <= 1 &&
      (bounds[1] - rect.top).abs() <= 1 &&
      (bounds[2] - rect.width).abs() <= 1 &&
      (bounds[3] - rect.height).abs() <= 1;
}

bool _inside(List<double> bounds, Rect rect) {
  return bounds[0] >= rect.left - 1 &&
      bounds[1] >= rect.top - 1 &&
      bounds[0] + bounds[2] <= rect.right + 1 &&
      bounds[1] + bounds[3] <= rect.bottom + 1;
}

void _fill(
  Map<String, Object?> target,
  Map<String, Object?> source,
  Iterable<String> keys,
) {
  for (final key in keys) {
    if (target[key] == null && source[key] != null) target[key] = source[key];
  }
}

String? _squash(String? text) {
  if (text == null) return null;
  final squashed = text.replaceAll(RegExp(r'\s+'), ' ').trim();
  return squashed.isEmpty ? null : squashed;
}

T? _findRender<T extends RenderObject>(Element el) {
  T? found;
  void visit(Element e) {
    if (found != null) return;
    if (e is RenderObjectElement) {
      final ro = e.renderObject;
      if (ro is T) {
        found = ro;
        return;
      }
    }
    e.visitChildren(visit);
  }

  visit(el);
  return found;
}

InlineSpan? _paragraphSpan(Element el) => _findRender<RenderParagraph>(el)?.text;

String? _paragraphText(Element el) => _paragraphSpan(el)?.toPlainText(
      includeSemanticsLabels: false,
      includePlaceholders: false,
    );

String? _editableText(Element el) {
  String? found;
  void visit(Element e) {
    if (found != null) return;
    final widget = e.widget;
    if (widget is EditableText) {
      found = widget.controller.text;
      return;
    }
    e.visitChildren(visit);
  }

  visit(el);
  return found;
}

dynamic _themeData(Element from) {
  dynamic data;
  from.visitAncestorElements((ancestor) {
    if (ancestor.widget.runtimeType.toString() == 'Theme') {
      data = (ancestor.widget as dynamic).data;
      return false;
    }
    return true;
  });
  return data;
}

bool _isOutline(dynamic border) =>
    border != null && border.runtimeType.toString() == 'OutlineInputBorder';

Map<String, Object?> _decoratorStyle(Element field) {
  Element? found;
  void visit(Element e) {
    if (found != null) return;
    if (_nameOf(e.widget) == 'InputDecorator') {
      found = e;
      return;
    }
    e.visitChildren(visit);
  }

  field.visitChildren(visit);
  final decorator = found;
  if (decorator == null) return {};
  final style = <String, Object?>{};
  try {
    final dynamic decoration = (decorator.widget as dynamic).decoration;
    final dynamic fill = decoration.fillColor;
    if (decoration.filled == true && fill is Color && _visibleColor(fill)) {
      style['background'] = hexColor(fill);
    }
    final bool hasError = decoration.errorText != null || decoration.error != null;
    final bool disabled = decoration.enabled == false;
    final dynamic stateBorder = hasError
        ? decoration.errorBorder
        : disabled
            ? decoration.disabledBorder
            : decoration.enabledBorder;
    final dynamic border = stateBorder ?? decoration.border;
    if (!_isOutline(border)) return style;
    final dynamic radius = border.borderRadius;
    if (radius is BorderRadius && radius.topLeft.x > 0) {
      style['radius'] = radius.topLeft.x;
    }
    final dynamic own = border.borderSide;
    if (own is! BorderSide || own.style == BorderStyle.none) return style;
    if (stateBorder != null) {
      if (own.width > 0) {
        style['borderWidth'] = own.width;
        style['borderColor'] = hexColor(own.color);
      }
      return style;
    }
    final dynamic theme = _themeData(decorator);
    if (theme == null || theme.useMaterial3 != true || disabled) return style;
    final dynamic colors = theme.colorScheme;
    final dynamic color = hasError ? colors.error : colors.outline;
    if (color is Color) {
      style['borderWidth'] = 1;
      style['borderColor'] = hexColor(color);
    }
  } catch (_) {
    return style;
  }
  return style;
}

Element? _soleText(Element button) {
  final texts = <Element>[];
  var blocked = false;
  void visit(Element e) {
    if (blocked) return;
    final widget = e.widget;
    if (_idOf(widget) != null) {
      blocked = true;
      return;
    }
    if (widget is Icon) return;
    if (widget is Text || widget is RichText) {
      texts.add(e);
      return;
    }
    e.visitChildren(visit);
  }

  button.visitChildren(visit);
  if (blocked || texts.length != 1) return null;
  return _squash(_paragraphText(texts.first)) == null ? null : texts.first;
}

TextStyle? _firstStyle(InlineSpan span) {
  if (span.style != null) return span.style;
  TextStyle? found;
  span.visitChildren((child) {
    found = _firstStyle(child);
    return found == null;
  });
  return found;
}

String? _resolveFamily(TextStyle style, Set<String>? loaded) {
  final family = style.fontFamily;
  String? chosen;
  if (loaded != null) {
    for (final candidate in [
      if (family != null) family,
      ...?style.fontFamilyFallback,
    ]) {
      if (loaded.contains(candidate)) {
        chosen = candidate;
        break;
      }
    }
    if (chosen == null && family != null) {
      final stripped = family.replaceFirst(RegExp(r'_[A-Za-z0-9]+$'), '');
      if (stripped != family && loaded.contains(stripped)) chosen = stripped;
    }
  }
  return (chosen ?? family)?.replaceFirst(RegExp(r'^packages/[^/]+/'), '');
}

Map<String, Object?> _spanStyle(InlineSpan? span, Set<String>? loaded) {
  final style = span == null ? null : _firstStyle(span);
  if (style == null) return {};
  final family = _resolveFamily(style, loaded);
  final size = style.fontSize;
  final height = style.height;
  final color = style.color;
  return {
    if (color != null) 'color': hexColor(color),
    if (size != null) 'fontSize': size,
    if (style.fontWeight != null) 'fontWeight': style.fontWeight!.value,
    if (family != null && family.isNotEmpty) 'fontFamily': family,
    if (size != null && height != null) 'lineHeight': height * size,
  };
}

bool _visibleColor(Color? color) =>
    color != null && (color.toARGB32() >> 24) & 0xFF != 0;

Rect? _visualRect(Element el) {
  Rect? result;
  void visit(Element e) {
    if (result != null) return;
    if (e is RenderObjectElement) {
      final ro = e.renderObject;
      if (ro is RenderPhysicalModel || ro is RenderPhysicalShape) {
        result = _rectOf(e);
        return;
      }
    }
    e.visitChildren(visit);
  }

  el.visitChildren(visit);
  return result;
}

Map<String, Object?> _chrome(Element el, Rect rect) {
  Map<String, Object?>? result;
  void visit(Element e) {
    if (result != null) return;
    if (e is RenderObjectElement) {
      final ro = e.renderObject;
      if (ro is! RenderBox || !ro.attached || !ro.hasSize) return;
      final r = _rectOf(e);
      if (r == null || !_near([r.left, r.top, r.width, r.height], rect)) return;
      final style = _renderStyle(ro);
      if (style.isNotEmpty) {
        result = style;
        return;
      }
    }
    e.visitChildren(visit);
  }

  visit(el);
  return result ?? {};
}

Map<String, Object?> _renderStyle(RenderBox ro) {
  final size = ro.size;
  final style = <String, Object?>{};
  if (ro is RenderPhysicalModel) {
    if (_visibleColor(ro.color)) style['background'] = hexColor(ro.color);
    if (ro.shape == BoxShape.circle) {
      style['radius'] = math.min(size.width, size.height) / 2;
    } else {
      final radius = ro.borderRadius?.topLeft.x;
      if (radius != null && radius > 0) style['radius'] = radius;
    }
    if (ro.elevation > 0) style['shadow'] = true;
  } else if (ro is RenderPhysicalShape) {
    if (_visibleColor(ro.color)) style['background'] = hexColor(ro.color);
    final clipper = ro.clipper;
    if (clipper is ShapeBorderClipper) {
      _shapeStyle(clipper.shape, size, style);
    }
    if (ro.elevation > 0) style['shadow'] = true;
  } else if (ro is RenderDecoratedBox) {
    final decoration = ro.decoration;
    if (ro.position == DecorationPosition.background &&
        decoration is BoxDecoration) {
      _decorationStyle(decoration, size, style);
    }
  }
  return style;
}

void _shapeStyle(ShapeBorder shape, Size size, Map<String, Object?> style) {
  double? radius;
  if (shape is RoundedRectangleBorder) {
    radius = shape.borderRadius.resolve(TextDirection.ltr).topLeft.x;
  } else if (shape is ContinuousRectangleBorder) {
    radius = shape.borderRadius.resolve(TextDirection.ltr).topLeft.x;
  } else if (shape is StadiumBorder || shape is CircleBorder) {
    radius = math.min(size.width, size.height) / 2;
  }
  if (radius != null && radius > 0) style['radius'] = radius;
  if (shape is OutlinedBorder) {
    final side = shape.side;
    if (side.style != BorderStyle.none && side.width > 0) {
      style['borderWidth'] = side.width;
      style['borderColor'] = hexColor(side.color);
    }
  }
}

void _decorationStyle(
  BoxDecoration decoration,
  Size size,
  Map<String, Object?> style,
) {
  if (_visibleColor(decoration.color)) {
    style['background'] = hexColor(decoration.color!);
  }
  final border = decoration.border;
  if (border is Border) {
    final side = border.top;
    if (side.style != BorderStyle.none && side.width > 0) {
      style['borderWidth'] = side.width;
      style['borderColor'] = hexColor(side.color);
    }
  }
  if (decoration.shape == BoxShape.circle) {
    style['radius'] = math.min(size.width, size.height) / 2;
  } else {
    final radius = decoration.borderRadius?.resolve(TextDirection.ltr).topLeft.x;
    if (radius != null && radius > 0) style['radius'] = radius;
  }
  final shadows = decoration.boxShadow;
  if (shadows != null && shadows.isNotEmpty) style['shadow'] = true;
}
