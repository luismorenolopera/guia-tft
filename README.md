# Guía TFT

App de escritorio en Rust para elegir compo rápido en TFT (set 19). Marcas tus componentes, objetos,
campeones y aumentos, y las compos se reordenan al instante.

## Uso

- **Componentes y objetos:** clic suma uno, clic derecho lo quita.
- **Campeones y aumentos:** clic marca o desmarca.
- **Ctrl+F** busca en todo, en español o en inglés. **Esc** limpia para la siguiente partida.
- Borde verde: ya lo tienes o lo puedes armar. Borde dorado: tienes un componente.

## Cómo ordena

Parte de la posición media de cada compo en el meta y suma puntos (`src/score.rs`) por:

1. Objetos que ya tienes o puedes armar, sin gastar un componente dos veces. Pesan más los del carry principal.
2. Componentes sueltos que sirven para un objeto de la compo.
3. Campeones de la compo que ya tienes.
4. Emblemas y aumentos que nombran el rasgo principal o un campeón de la compo.

Los aumentos genéricos (oro, experiencia, etc.) no cambian el orden: solo muestran su nivel en OP.GG.
No hay datos públicos que los relacionen con cada compo.

## Datos

- Campeones, objetos, aumentos e íconos: Riot Data Dragon.
- Compos y nivel de los aumentos: [OP.GG](https://op.gg/tft/meta-trends/comps).
- Recetas: CommunityDragon (`assets/recipes.json`), extraídas del set 18.

Se actualizan al abrir la app y con el botón Actualizar. Sin conexión usa la última copia guardada en
`%LOCALAPPDATA%\guia-tft`, o la que viene dentro del ejecutable. Para cambiar de set, edita `SET` en `src/data.rs`.

## Compilar

    cargo run --release
    cargo test

Proyecto de fans. No está avalado por Riot Games.
