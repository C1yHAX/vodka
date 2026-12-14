# CNF · Windows x64

## Deutsch

Diese Ausgabe basiert auf VODKA 0.7.3. Erstellen Sie das Paket aus dem geprüften Commit von `cnf-updater`. Die Versionsprüfung verwendet bei einer CNF-Revision ausschließlich [C1yHAX/vodka](https://github.com/C1yHAX/vodka/releases). Ohne die Revision bleiben die offiziellen Updatequellen erhalten.

Verwenden Sie den Ordner `shader-replace` aus dem geprüften Windows-Archiv derselben offiziellen Version. Passen Sie den Beispielpfad an. Das Skript vergleicht das zusammengestellte Paket vor der Ausgabe mit der im Launcher hinterlegten Prüfsumme. Ein lokaler Build mit passendem Shader-Compiler kann den Parameter `-CnfShaderDir` weglassen.

```powershell
.\scripts\build-release.ps1 -SkipInstaller -CnfRevision 1 -CnfShaderDir "D:\VODKA\0.7.3\shader-replace"
```

Prüfen Sie in `dist\cnf` die Datei `vodka-cnf-0.7.3-1-win64.zip` und die Prüfsumme in `SHA256SUMS.txt`. Testen Sie den Wechsel von 0.7.2-cnf.1 und die Rückkehr auf einer Kopie. Das Shader-Paket entspricht Version 0.7.2. VODKA prüft die Integrität des mitgelieferten Pakets und ergänzt fehlende Shader-Begleitdateien bei der Prüfung oder vor dem Start. Vorhandene Dateien bleiben dabei erhalten. Bei einer eigenen Shader-Auswahl verwenden Sie das vollständige, passende Paket.

Veröffentlichen Sie nach der Freigabe den geprüften Commit unter `v0.7.3-cnf.1` mit dem Archiv, den Prüfsummen, Änderungshinweisen, Lizenzen und dem vollständigen zugehörigen Quellcode. Behalten Sie ältere Tags für die Rückkehr zu früheren Versionen. Erhöhen Sie für eine weitere Ausgabe die CNF-Revision.

## English

Use the verified `cnf-updater` commit and the command above. Set the example path to the verified shader-replace folder from the matching upstream Windows archive. The script checks the staged files against the launcher fingerprint. Omit -CnfShaderDir when the local compiler produces identical output. CNF revisions use only [C1yHAX/vodka](https://github.com/C1yHAX/vodka/releases) for updates. Ordinary builds retain the official sources. Check the ZIP and SHA256SUMS.txt in `dist/cnf`. Test the transition from 0.7.2-cnf.1 and rollback on a copy. The packaged shaders match 0.7.2. VODKA verifies the bundled pack and restores missing binding files during setup checks or before launch. The repair preserves existing files and custom shader directories.

Once approved, publish the tested commit as `v0.7.3-cnf.1` with the archive, checksums, release notes, licenses and corresponding source. Retain older tags and increment the CNF revision for later releases.
