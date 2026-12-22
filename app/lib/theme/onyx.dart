import 'package:material_ui/material_ui.dart';

/// Onyx & gold: a warm near-black surface with gold accents.
abstract final class Onyx {
  // Surfaces, darkest to lightest.
  static const bg = Color(0xFF0B0A09);
  static const sidebar = Color(0xFF0F0E0C);
  static const card = Color(0xFF151412);
  static const raised = Color(0xFF1C1A17);
  static const border = Color(0xFF2A2621);
  static const borderSoft = Color(0xFF211E1A);

  // Gold.
  static const gold = Color(0xFFE4C07B);
  static const goldBright = Color(0xFFF3DBA6);
  static const goldDeep = Color(0xFFB8904F);
  static const onGold = Color(0xFF1A140A);

  // Text.
  static const text = Color(0xFFF4EEE4);
  static const textMuted = Color(0xFFA39C90);
  static const textFaint = Color(0xFF6F695F);

  // Status.
  static const green = Color(0xFF6BD69A);
  static const amber = Color(0xFFF0B651);
  static const coral = Color(0xFFF07F6E);
  static const violet = Color(0xFFB9A2F6);
  static const blue = Color(0xFF86AEF6);

  static const goldGradient = LinearGradient(
    begin: Alignment.topLeft,
    end: Alignment.bottomRight,
    colors: [goldBright, gold, goldDeep],
  );

  /// The large hero card: a faint warm glow in the top right.
  static const heroGradient = LinearGradient(
    begin: Alignment.topRight,
    end: Alignment.bottomLeft,
    colors: [Color(0xFF2A241A), Color(0xFF181613), Color(0xFF121110)],
    stops: [0, 0.45, 1],
  );

  static const radius = 20.0;
  static const radiusSmall = 14.0;

  static const tabular = [FontFeature.tabularFigures()];

  /// Small uppercase label, as in "RECOVERABLE NOW".
  static const eyebrow = TextStyle(
    fontSize: 11,
    fontWeight: FontWeight.w600,
    letterSpacing: 1.6,
    color: textMuted,
  );

  static ThemeData theme() {
    const scheme = ColorScheme.dark(
      primary: gold,
      onPrimary: onGold,
      primaryContainer: Color(0xFF3A3020),
      onPrimaryContainer: goldBright,
      secondary: goldBright,
      onSecondary: onGold,
      secondaryContainer: raised,
      onSecondaryContainer: text,
      tertiary: amber,
      tertiaryContainer: Color(0xFF33281A),
      onTertiaryContainer: Color(0xFFFBE3B8),
      error: coral,
      onError: onGold,
      surface: bg,
      onSurface: text,
      onSurfaceVariant: textMuted,
      surfaceContainerLowest: bg,
      surfaceContainerLow: card,
      surfaceContainer: card,
      surfaceContainerHigh: raised,
      surfaceContainerHighest: Color(0xFF24211D),
      outline: textFaint,
      outlineVariant: border,
    );
    final base = ThemeData(
      colorScheme: scheme,
      useMaterial3: true,
      brightness: Brightness.dark,
    );
    final tt = base.textTheme.apply(
      bodyColor: Onyx.text,
      displayColor: Onyx.text,
    );
    final roundSmall = RoundedRectangleBorder(
      borderRadius: BorderRadius.circular(radiusSmall),
    );
    WidgetStateProperty<Color?> goldWhenSelected(Color? off) =>
        WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.disabled)
              ? textFaint.withValues(alpha: 0.4)
              : s.contains(WidgetState.selected)
              ? gold
              : off,
        );

    return base.copyWith(
      scaffoldBackgroundColor: bg,
      canvasColor: bg,
      splashFactory: InkSparkle.splashFactory,
      textTheme: tt.copyWith(
        headlineSmall: tt.headlineSmall?.copyWith(
          fontWeight: FontWeight.w500,
          letterSpacing: -0.3,
        ),
        titleLarge: tt.titleLarge?.copyWith(fontWeight: FontWeight.w500),
        titleMedium: tt.titleMedium?.copyWith(fontWeight: FontWeight.w500),
        titleSmall: tt.titleSmall?.copyWith(fontWeight: FontWeight.w600),
        bodySmall: tt.bodySmall?.copyWith(color: textMuted),
      ),
      cardTheme: CardThemeData(
        color: card,
        elevation: 0,
        margin: EdgeInsets.zero,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(radius),
          side: const BorderSide(color: border),
        ),
      ),
      dividerTheme: const DividerThemeData(
        color: borderSoft,
        space: 1,
        thickness: 1,
      ),
      iconTheme: const IconThemeData(color: textMuted, size: 20),
      listTileTheme: ListTileThemeData(
        iconColor: textMuted,
        subtitleTextStyle: tt.bodySmall?.copyWith(color: textMuted),
        shape: roundSmall,
      ),
      filledButtonTheme: FilledButtonThemeData(
        style: FilledButton.styleFrom(
          backgroundColor: gold,
          foregroundColor: onGold,
          disabledBackgroundColor: raised,
          disabledForegroundColor: textFaint,
          padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 16),
          shape: roundSmall,
          textStyle: const TextStyle(fontWeight: FontWeight.w600),
        ),
      ),
      outlinedButtonTheme: OutlinedButtonThemeData(
        style: OutlinedButton.styleFrom(
          foregroundColor: Onyx.text,
          side: const BorderSide(color: border),
          padding: const EdgeInsets.symmetric(horizontal: 18, vertical: 16),
          shape: roundSmall,
        ),
      ),
      textButtonTheme: TextButtonThemeData(
        style: TextButton.styleFrom(
          foregroundColor: gold,
          shape: roundSmall,
          textStyle: const TextStyle(fontWeight: FontWeight.w500),
        ),
      ),
      iconButtonTheme: IconButtonThemeData(
        style: IconButton.styleFrom(foregroundColor: textMuted),
      ),
      checkboxTheme: CheckboxThemeData(
        fillColor: goldWhenSelected(Colors.transparent),
        checkColor: const WidgetStatePropertyAll(onGold),
        side: const BorderSide(color: textFaint, width: 1.5),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(5)),
      ),
      switchTheme: SwitchThemeData(
        thumbColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? onGold : textMuted,
        ),
        trackColor: goldWhenSelected(raised),
        trackOutlineColor: WidgetStateProperty.resolveWith(
          (s) => s.contains(WidgetState.selected) ? gold : border,
        ),
      ),
      sliderTheme: const SliderThemeData(
        activeTrackColor: gold,
        inactiveTrackColor: raised,
        thumbColor: goldBright,
        overlayColor: Color(0x22E4C07B),
        valueIndicatorColor: raised,
        valueIndicatorTextStyle: TextStyle(color: gold),
        trackHeight: 4,
      ),
      progressIndicatorTheme: const ProgressIndicatorThemeData(
        color: gold,
        linearTrackColor: raised,
        borderRadius: BorderRadius.all(Radius.circular(4)),
      ),
      segmentedButtonTheme: SegmentedButtonThemeData(
        style: ButtonStyle(
          backgroundColor: WidgetStateProperty.resolveWith(
            (s) => s.contains(WidgetState.selected)
                ? gold.withValues(alpha: 0.16)
                : card,
          ),
          foregroundColor: WidgetStateProperty.resolveWith(
            (s) => s.contains(WidgetState.selected) ? gold : textMuted,
          ),
          side: const WidgetStatePropertyAll(BorderSide(color: border)),
          shape: WidgetStatePropertyAll(roundSmall),
          padding: const WidgetStatePropertyAll(
            EdgeInsets.symmetric(horizontal: 16, vertical: 14),
          ),
        ),
      ),
      inputDecorationTheme: InputDecorationTheme(
        filled: true,
        fillColor: card,
        hintStyle: const TextStyle(color: textFaint),
        prefixIconColor: textMuted,
        contentPadding: const EdgeInsets.symmetric(
          horizontal: 16,
          vertical: 14,
        ),
        border: OutlineInputBorder(
          borderRadius: BorderRadius.circular(radiusSmall),
          borderSide: const BorderSide(color: border),
        ),
        enabledBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(radiusSmall),
          borderSide: const BorderSide(color: border),
        ),
        focusedBorder: OutlineInputBorder(
          borderRadius: BorderRadius.circular(radiusSmall),
          borderSide: BorderSide(color: gold.withValues(alpha: 0.6)),
        ),
      ),
      dialogTheme: DialogThemeData(
        backgroundColor: raised,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(24),
          side: const BorderSide(color: border),
        ),
      ),
      popupMenuTheme: PopupMenuThemeData(
        color: raised,
        shape: RoundedRectangleBorder(
          borderRadius: BorderRadius.circular(radiusSmall),
          side: const BorderSide(color: border),
        ),
      ),
      dropdownMenuTheme: const DropdownMenuThemeData(
        menuStyle: MenuStyle(backgroundColor: WidgetStatePropertyAll(raised)),
      ),
      tooltipTheme: TooltipThemeData(
        decoration: BoxDecoration(
          color: raised,
          borderRadius: BorderRadius.circular(8),
          border: Border.all(color: border),
        ),
        textStyle: const TextStyle(color: Onyx.text, fontSize: 12),
      ),
      expansionTileTheme: const ExpansionTileThemeData(
        iconColor: gold,
        collapsedIconColor: textMuted,
        shape: Border(),
        collapsedShape: Border(),
        tilePadding: EdgeInsets.symmetric(horizontal: 16, vertical: 6),
      ),
      chipTheme: ChipThemeData(
        backgroundColor: card,
        selectedColor: gold.withValues(alpha: 0.16),
        checkmarkColor: gold,
        side: const BorderSide(color: border),
        labelStyle: const TextStyle(color: Onyx.text),
        shape: RoundedRectangleBorder(borderRadius: BorderRadius.circular(12)),
      ),
      scrollbarTheme: ScrollbarThemeData(
        thumbColor: WidgetStatePropertyAll(textFaint.withValues(alpha: 0.4)),
        radius: const Radius.circular(8),
      ),
      snackBarTheme: const SnackBarThemeData(
        backgroundColor: raised,
        contentTextStyle: TextStyle(color: Onyx.text),
      ),
    );
  }
}
