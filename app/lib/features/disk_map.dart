import 'package:material_ui/material_ui.dart';

import '../src/rust/api/engine.dart';
import '../state/disk_explorer.dart';
import '../theme/onyx.dart';
import '../util/format.dart';
import '../util/treemap.dart';

// Told apart by people with any kind of colour vision.
const _folderColor = Color(0xFF96690C);
const _fileColor = Color(0xFF3C69B4);

Color _fill(Color color) =>
    Color.alphaBlend(color.withValues(alpha: 0.3), Onyx.card);

/// The open folder as areas: the larger an item, the larger its area.
class DiskMap extends StatelessWidget {
  const DiskMap({super.key, required this.disk, required this.folder});
  final DiskExplorer disk;
  final DiskFolder folder;

  /// Items with a smaller area, in square pixels, are drawn as one.
  static const _smallest = 160.0;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Expanded(
        child: ClipRRect(
          borderRadius: BorderRadius.circular(Onyx.radiusSmall),
          child: LayoutBuilder(builder: (context, box) => _map(box.biggest)),
        ),
      ),
      const SizedBox(height: 12),
      const Wrap(
        spacing: 18,
        runSpacing: 6,
        children: [
          _Key(_folderColor, 'Folder: click to open'),
          _Key(_fileColor, 'File or app: click to select'),
          _Key(Onyx.textFaint, 'Smaller items'),
        ],
      ),
    ],
  );

  Widget _map(Size size) {
    final measured = folder.items.where((i) => i.bytes > 0).toList();
    final total = measured.fold(folder.smallBytes, (a, i) => a + i.bytes);
    if (total <= 0) {
      return const Center(
        child: Text('Nothing here', style: TextStyle(color: Onyx.textMuted)),
      );
    }
    final least = _smallest * total / (size.width * size.height);
    final shown = measured.where((i) => i.bytes >= least).toList();
    final restCount = folder.smallCount + measured.length - shown.length;
    final restBytes = total - shown.fold<int>(0, (a, i) => a + i.bytes);
    final areas = treemap([
      for (final i in shown) i.bytes.toDouble(),
      if (restBytes > 0) restBytes.toDouble(),
    ], size);
    return Stack(
      children: [
        for (final (i, item) in shown.indexed)
          Positioned.fromRect(
            rect: areas[i].deflate(1),
            child: _item(item, areas[i].size, total),
          ),
        if (restBytes > 0)
          Positioned.fromRect(
            rect: areas.last.deflate(1),
            child: _Area(
              name: '${formatCount(restCount)} smaller items',
              size: formatBytes(restBytes),
              color: Onyx.textFaint,
              area: areas.last.size,
            ),
          ),
      ],
    );
  }

  Widget _item(DiskItem item, Size area, int total) {
    final opens = item.kind == DiskKind.folder && item.measured;
    final percent = 100 * item.bytes / total;
    return _Area(
      name: baseName(item.path),
      size: formatBytes(item.bytes),
      note: [
        percent < 1 ? 'less than 1%' : '${percent.round()}%',
        if (!opens && item.locked != null) 'can only be viewed: ${item.locked}',
      ].join(', '),
      color: item.kind == DiskKind.folder ? _folderColor : _fileColor,
      area: area,
      selected: disk.selected.contains(item.path),
      onTap: opens
          ? () => disk.open(item.path)
          : item.locked == null
          ? () => disk.toggle(item)
          : null,
    );
  }
}

class _Area extends StatelessWidget {
  const _Area({
    required this.name,
    required this.size,
    required this.color,
    required this.area,
    this.note,
    this.selected = false,
    this.onTap,
  });
  final String name;
  final String size;
  final String? note;
  final Color color;
  final Size area;
  final bool selected;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) {
    final about = '$name\n$size${note == null ? '' : ' · $note'}';
    const text = TextStyle(color: Onyx.text, fontSize: 12.5, height: 1.3);
    return Tooltip(
      message: about,
      excludeFromSemantics: true,
      child: Semantics(
        label: about,
        button: onTap != null,
        selected: selected,
        excludeSemantics: true,
        onTap: onTap,
        child: Material(
          color: _fill(color),
          shape: RoundedRectangleBorder(
            borderRadius: BorderRadius.circular(6),
            side: selected
                ? const BorderSide(color: Onyx.goldBright, width: 3)
                : BorderSide(color: color),
          ),
          clipBehavior: Clip.antiAlias,
          child: InkWell(
            onTap: onTap,
            child: area.width < 64 || area.height < 30
                ? const SizedBox.expand()
                : Padding(
                    padding: const EdgeInsets.fromLTRB(8, 6, 8, 4),
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Row(
                          children: [
                            if (selected) ...[
                              const Icon(
                                Icons.check_circle,
                                size: 15,
                                color: Onyx.goldBright,
                              ),
                              const SizedBox(width: 5),
                            ],
                            Expanded(
                              child: Text(
                                name,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                                style: text.copyWith(
                                  fontWeight: FontWeight.w600,
                                ),
                              ),
                            ),
                          ],
                        ),
                        if (area.height >= 48)
                          Text(
                            size,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                            style: text.copyWith(fontFeatures: Onyx.tabular),
                          ),
                      ],
                    ),
                  ),
          ),
        ),
      ),
    );
  }
}

class _Key extends StatelessWidget {
  const _Key(this.color, this.label);
  final Color color;
  final String label;

  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    children: [
      Container(
        width: 12,
        height: 12,
        decoration: BoxDecoration(
          color: _fill(color),
          border: Border.all(color: color),
          borderRadius: BorderRadius.circular(3),
        ),
      ),
      const SizedBox(width: 7),
      Text(label, style: const TextStyle(fontSize: 12, color: Onyx.textMuted)),
    ],
  );
}
