# CNF Controls · Windows x64

## Deutsch

Die CNF-Ausgabe prüft beim Start und über **Nach Updates suchen** die neueste reguläre Veröffentlichung von [C1yHAX/vodka](https://github.com/C1yHAX/vodka/releases). Sie lädt das Paket erst nach Ihrer Bestätigung. Der Launcher zeigt die vollständige Version an, zum Beispiel `v0.6.3-cnf.1`. Falls der Zusatz fehlt, übernehmen Sie die aktuelle Windows-ZIP einmal manuell.

Für eine neue Ausgabe auf Basis von 0.6.3 erhöhen Sie die Revisionsnummer. Bauen Sie aus dem Commit, den Sie veröffentlichen möchten.

```powershell
.\scripts\build-release.ps1 -SkipInstaller -CnfRevision 2
```

Veröffentlichen Sie den Commit unter `v0.6.3-cnf.2` als **Latest** auf dem Fork. Laden Sie aus `dist\cnf` die Dateien `vodka-cnf-0.6.3-2-win64.zip` und `SHA256SUMS.txt` hoch. Stellen Sie den vollständigen zugehörigen Quellcode, Änderungshinweise und Lizenztexte bereit. Berechnen Sie die Prüfsummen nach jeder Änderung am Archiv neu. Bei einer neuen Basis wie 0.6.4 können Sie wieder mit Revision 1 beginnen.

## English

The CNF launcher checks [C1yHAX/vodka](https://github.com/C1yHAX/vodka/releases) on startup and on demand. Downloads require confirmation. If the installed version lacks the `-cnf.N` suffix, install the current portable ZIP manually once.

For another build based on 0.6.3, increment the revision. Run the command above from the commit you intend to tag. Publish `v0.6.3-cnf.2` as the latest regular release, with `vodka-cnf-0.6.3-2-win64.zip` and `SHA256SUMS.txt` from `dist\cnf`. Include the complete corresponding source, modification notices and licenses. Recalculate checksums after any archive edits. A newer base version can start at revision 1 again.

The updater compares the base version first, then the numeric CNF revision. It checks the archive against the published SHA-256 and checks the launcher's embedded version before replacing files. Builds without `-CnfRevision` retain the original upstream update sources.
