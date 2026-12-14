![Noto](assets/logo_wide.png)

Notas rápidas para Windows: grupos, vista Markdown y temas claro, cálido y oscuro.

**Versión 1.0** · creado por **Osen**

La interfaz está en español e inglés; se cambia con el botón `ES / EN`.
*Available in English: use the `ES / EN` button.*

## Instalar

Copia `noto.exe` donde quieras y ábrelo. No necesita instalador.

Las notas se guardan como archivos `.md` en `Documentos\\Notas` (cada grupo es una subcarpeta).
La carpeta se crea al guardar la primera nota. Para usar otra, define la variable `NOTAS_DIR`.
Las preferencias quedan en `%APPDATA%\\Noto\\ajustes.txt`.

## Compilar

```sh
cargo build --release
```

El ejecutable queda en `target/release/noto.exe`.

## Licencias

La tipografía [Outfit](assets/fonts/OFL.txt) se distribuye bajo la SIL Open Font License.
