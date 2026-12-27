"""Which parts of Qt a package can do without."""

# The application draws its controls in the plain style. Qt's file dialog brings all others along.
STYLES = ["Fusion", "Imagine", "Material", "Universal", "FluentWinUI3", "Windows", "macOS", "iOS", "designer"]


def is_unused(path):
    """Whether a file or folder of Qt belongs to a style that is never shown."""
    parts = path.parts
    if "NativeStyle" in parts:
        return True
    if any(folder == "Controls" and style in STYLES for folder, style in zip(parts, parts[1:])):
        return True
    return any(f"QuickControls2{style}" in path.name for style in STYLES)
