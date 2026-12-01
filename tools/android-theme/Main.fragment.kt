
fun main() {
    println("palette,mode,role,argb,packed")
    for (p in PitcheeThemePalette.entries) for (dark in listOf(false, true)) {
        val s = themeColorScheme(p, dark)
        val roles = linkedMapOf(
            "primary" to s.primary, "onPrimary" to s.onPrimary,
            "primaryContainer" to s.primaryContainer, "onPrimaryContainer" to s.onPrimaryContainer,
            "inversePrimary" to s.inversePrimary,
            "secondary" to s.secondary, "onSecondary" to s.onSecondary,
            "secondaryContainer" to s.secondaryContainer, "onSecondaryContainer" to s.onSecondaryContainer,
            "tertiary" to s.tertiary, "onTertiary" to s.onTertiary,
            "tertiaryContainer" to s.tertiaryContainer, "onTertiaryContainer" to s.onTertiaryContainer,
            "background" to s.background, "onBackground" to s.onBackground,
            "surface" to s.surface, "onSurface" to s.onSurface,
            "surfaceVariant" to s.surfaceVariant, "onSurfaceVariant" to s.onSurfaceVariant,
            "surfaceDim" to s.surfaceDim, "surfaceBright" to s.surfaceBright,
            "surfaceContainerLowest" to s.surfaceContainerLowest,
            "surfaceContainerLow" to s.surfaceContainerLow,
            "surfaceContainer" to s.surfaceContainer,
            "surfaceContainerHigh" to s.surfaceContainerHigh,
            "surfaceContainerHighest" to s.surfaceContainerHighest,
            "inverseSurface" to s.inverseSurface, "inverseOnSurface" to s.inverseOnSurface,
            "outline" to s.outline, "outlineVariant" to s.outlineVariant,
            "error" to s.error, "onError" to s.onError,
            "errorContainer" to s.errorContainer, "onErrorContainer" to s.onErrorContainer,
            "scrim" to s.scrim, "surfaceTint" to s.surfaceTint,
            "primaryFixed" to s.primaryFixed, "primaryFixedDim" to s.primaryFixedDim,
            "onPrimaryFixed" to s.onPrimaryFixed, "onPrimaryFixedVariant" to s.onPrimaryFixedVariant,
            "secondaryFixed" to s.secondaryFixed, "secondaryFixedDim" to s.secondaryFixedDim,
            "onSecondaryFixed" to s.onSecondaryFixed, "onSecondaryFixedVariant" to s.onSecondaryFixedVariant,
            "tertiaryFixed" to s.tertiaryFixed, "tertiaryFixedDim" to s.tertiaryFixedDim,
            "onTertiaryFixed" to s.onTertiaryFixed, "onTertiaryFixedVariant" to s.onTertiaryFixedVariant,
        )
        for ((role, color) in roles) {
            println("${p.storageId},${if (dark) "dark" else "light"},$role,%08X,%016X".format(color.toArgb(), color.value.toLong()))
        }
        for ((role, color) in listOf("primary" to s.primary, "secondary" to s.secondary, "tertiary" to s.tertiary)) {
            System.err.println("${p.storageId},${if (dark) "dark" else "light"},$role,${color.luminance()},%08X".format(color.luminance().toRawBits()))
        }
    }
}
