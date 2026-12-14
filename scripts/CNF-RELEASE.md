# CNF · Windows x64

## Deutsch

Diese Ausgabe basiert auf VODKA 0.7.2. Erstellen Sie das Paket aus dem geprüften Commit von `cnf-updater`. Die Versionsprüfung verwendet bei einer CNF-Revision ausschließlich [C1yHAX/vodka](https://github.com/C1yHAX/vodka/releases). Ohne die Revision bleiben die offiziellen Updatequellen erhalten.

```powershell
.\scripts\build-release.ps1 -SkipInstaller -CnfRevision 1
```

Prüfen Sie in `dist\cnf` die Datei `vodka-cnf-0.7.2-1-win64.zip` und die Prüfsumme in `SHA256SUMS.txt`. Testen Sie den Wechsel von 0.7.1-cnf.2 und die Rückkehr auf einer Kopie. Das Archiv enthält 16 zusätzliche Shader-Begleitdateien. Ältere Launcher überspringen diese beim Entpacken. Der neue Launcher ergänzt fehlende Dateien vor dem ersten Start nur für das zugehörige Programmpaket. Er überschreibt keine vorhandenen Begleitdateien. Bei einer eigenen Shader-Auswahl verwenden Sie das vollständige, passende Paket.

Veröffentlichen Sie nach der Freigabe den geprüften Commit unter `v0.7.2-cnf.1` mit dem Archiv, den Prüfsummen, Änderungshinweisen, Lizenzen und dem vollständigen zugehörigen Quellcode. Behalten Sie ältere Tags für die Rückkehr zu früheren Versionen. Erhöhen Sie für eine weitere Ausgabe die CNF-Revision.

## English

Use the verified `cnf-updater` commit and the command above. CNF revisions use only [C1yHAX/vodka](https://github.com/C1yHAX/vodka/releases) for updates. Ordinary builds retain the official sources. Check the ZIP and SHA256SUMS.txt in `dist/cnf`. Test the transition from 0.7.1-cnf.2 and rollback on a copy. Older updaters skip the 16 new shader binding files. On first launch the matching package can restore missing files without replacing existing bindings or editing a custom shader pack.

Once approved, publish the tested commit as `v0.7.2-cnf.1` with the archive, checksums, release notes, licenses and corresponding source. Retain older tags and increment the CNF revision for later releases.
