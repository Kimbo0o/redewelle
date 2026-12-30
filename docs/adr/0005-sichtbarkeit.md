# 0005: Tray-Symbol und Overlay

- Status: angenommen, unter Fedora 45 mit GNOME 51 erprobt
- Datum: 2026-12-30

## Kontext

Man soll sehen, dass Redewelle läuft und wann sie zuhört.

## Entscheidung

- Ein Tray-Symbol zeigt den Zustand über die Farbe: weiß bereit, rot hört zu, blau verarbeitet. Unter macOS färbt das System das Symbol für „bereit“ passend zur Menüleiste. Die Zustände unterscheiden sich auch in der Form.
- Ein kleines Overlay zeigt „Hört zu“ bzw. „Verarbeitet“. Es darf dem Zielprogramm nie den Fokus nehmen, sonst scheitert das Einfügen.
- „Hört zu“ bleibt sichtbar, solange das Mikrofon aufnimmt. Der Fortschritt eines Downloads verdeckt es nicht, und ein Fehler aus dem vorigen Diktat erscheint erst nach der Aufnahme.
- Unter Linux laufen die Fenster über XWayland. Nur dort kann das Overlay den Fokus ablehnen und seinen Platz unten in der Mitte wählen.
- Das Symbol ist eine Schallwelle. Tray-Symbol und Overlay wurden aus je vier Entwürfen gewählt.
- Die Welle im Overlay bewegt sich gleichmäßig und folgt nicht der Lautstärke.
- Unter Linux spricht das Tray-Symbol das StatusNotifierItem-Protokoll direkt (`linux-ksni`), ohne libappindicator.

## Folgen

- GNOME zeigt Tray-Symbole nur mit der Erweiterung „AppIndicator and KStatusNotifierItem Support“.
- Bei gebrochener Bildschirmskalierung können die Fenster über XWayland leicht unscharf wirken.
- Unter Windows ist die weiße Welle auf einer hellen Taskleiste kaum zu sehen.

## Verworfen

- Overlay als reines Wayland-Fenster: Es erschien in der Bildschirmmitte und nahm vermutlich den Fokus; der Text kam dann oft nicht im Zielprogramm an.
- Eigene GNOME-Shell-Erweiterung für Anzeige und Taste: nicht nötig, Portale und XWayland reichen.
