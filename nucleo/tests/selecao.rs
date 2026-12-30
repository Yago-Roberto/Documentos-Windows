// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
use nucleo::selecao::{Letra, LinhaTexto, TextoDaPagina};

/// Escreve letras de 10 x 12 pontos.
#[derive(Default)]
struct Folha(Vec<Letra>, Vec<LinhaTexto>);

impl Folha {
    fn linha(&mut self, t: &str, x0: f32, y: f32, bloco: usize) {
        let inicio = self.0.len();
        self.0.extend(t.chars().enumerate().map(|(k, c)| {
            let x = x0 + 10.0 * k as f32;
            Letra { c, cantos: [x, y, x + 10.0, y, x, y + 12.0, x + 10.0, y + 12.0] }
        }));
        self.1.push(LinhaTexto { inicio, fim: self.0.len(), dx: 1.0, dy: 0.0, bloco });
    }
    fn pronta(self) -> TextoDaPagina {
        TextoDaPagina::novo(self.0, self.1)
    }
}

/// Linhas a cada 20 pontos, começando em (100, 100).
fn pagina(linhas: &[&str]) -> TextoDaPagina {
    let mut f = Folha::default();
    for (n, t) in linhas.iter().enumerate() {
        f.linha(t, 100.0, 100.0 + 20.0 * n as f32, 0);
    }
    f.pronta()
}

fn tudo(p: &TextoDaPagina) -> String {
    p.texto(0..p.letras.len())
}

#[test]
fn palavras() {
    let p = pagina(&["O guarda-corpo tem 3,50 m.", "fck: 30 MPa; ver nome@obra.com, ok"]);
    let em = |x, y| p.palavra(x, y).map(|r| p.texto(r));
    // Um pouco fora ainda vale; longe do texto, não. O ponto final não entra.
    for (x, y, t) in [(103.0, 105.0, "O"), (155.0, 105.0, "guarda-corpo"), (305.0, 105.0, "3,50"), (343.0, 105.0, "m"), (112.0, 125.0, "fck"), (300.0, 125.0, "nome@obra.com"), (96.0, 97.0, "O")] {
        assert_eq!(em(x, y).as_deref(), Some(t));
    }
    assert_eq!(em(100.0, 300.0), None);
    let vazia = pagina(&[]);
    assert_eq!((vazia.palavra(1.0, 1.0), vazia.posicao(1.0, 1.0)), (None, None));
}

#[test]
fn posicoes() {
    let p = pagina(&["abcd", "efgh"]);
    for (x, y, n) in [(90.0, 105.0, 0), (108.0, 105.0, 1), (300.0, 105.0, 4), (121.0, 126.0, 6)] {
        assert_eq!(p.posicao(x, y), Some(n));
    }
    assert_eq!((p.texto(1..3), p.texto(1..6), p.texto(0..1)), ("bc".into(), "bcd ef".into(), "a".into()));
}

#[test]
fn copia_como_paragrafo() {
    for (l, t) in [
        // Quebra porque a folha acabou: some. Quebra porque a pessoa quis: fica
        (&["O concreto da viga tem", "trinta megapascal de", "fck.", "Outra coisa aqui"][..], "O concreto da viga tem trinta megapascal de fck.\nOutra coisa aqui"),
        (&["Rua A", "Cidade B", "Pais C de nome bem longo"], "Rua A\nCidade B\nPais C de nome bem longo"),
        // Hífen de fim de linha
        (&["a arma-", "dura fica"], "a armadura fica"),
        (&["o guarda-corpo e o guarda-", "corpo"], "o guarda-corpo e o guarda-corpo"),
        (&["para fazê-", "lo"], "para fazê-lo"),
        (&["a so\u{AD}", "ft"], "a soft"),
        (&["• um", "• dois itens"], "• um\n• dois itens"),
    ] {
        assert_eq!(tudo(&pagina(l)), t);
    }
}

#[test]
fn junta_linhas_que_vieram_soltas() {
    // Entrelinha larga: cada linha vem num bloco. O passo maior separa os parágrafos
    let mut f = Folha::default();
    let l = [("primeira linha do", 100.0), ("paragrafo termina", 120.0), ("aqui neste ponto.", 140.0), ("Outro paragrafo o", 164.0), ("segue.", 184.0)];
    for (b, (t, y)) in l.iter().enumerate() {
        f.linha(t, 50.0, *y, b);
    }
    let p = f.pronta();
    let (um, dois) = ("primeira linha do paragrafo termina aqui neste ponto.", "Outro paragrafo o segue.");
    assert_eq!(tudo(&p), format!("{um}\n{dois}"));
    // Três cliques: o parágrafo inteiro, de qualquer letra dele
    for k in [0, 20, 40] {
        assert_eq!(p.texto(p.paragrafo(k)), um);
    }
    assert_eq!(p.texto(p.paragrafo(p.letras.len() - 1)), dois);
}

#[test]
fn nao_pula_de_coluna() {
    // A coluna da esquerda tem um vão entre dois parágrafos na altura de uma linha da direita
    let mut f = Folha::default();
    for (t, x, y, b) in [("esquerda de cima", 100.0, 100.0, 0), ("curta", 100.0, 114.0, 0), ("embaixo depois do vao", 100.0, 140.0, 1), ("direita um", 340.0, 100.0, 2), ("direita dois", 340.0, 126.0, 2)] {
        f.linha(t, x, y, b);
    }
    let p = f.pronta();
    assert_eq!(p.posicao(250.0, 120.0), Some(p.linhas[1].fim), "ao lado da linha curta");
    assert!(p.posicao(200.0, 132.0).unwrap() <= p.linhas[2].fim, "no vão, continua na esquerda");
    assert!(p.posicao(350.0, 130.0).unwrap() >= p.linhas[4].inicio, "na direita");
}

#[test]
fn faixas_por_linha() {
    let f = pagina(&["abcd", "efgh"]).faixas(2..6);
    assert_eq!(f, [[120.0, 100.0, 140.0, 100.0, 120.0, 112.0, 140.0, 112.0], [100.0, 120.0, 120.0, 120.0, 100.0, 132.0, 120.0, 132.0]]);
}

#[test]
fn texto_de_lado() {
    // Lido de baixo para cima, como a legenda na lateral de uma prancha
    let l: Vec<Letra> = "PLANTA A".chars().enumerate().map(|(k, c)| {
        let y = 500.0 - 10.0 * k as f32;
        Letra { c, cantos: [50.0, y, 50.0, y - 10.0, 62.0, y, 62.0, y - 10.0] }
    }).collect();
    let p = TextoDaPagina::novo(l, vec![LinhaTexto { inicio: 0, fim: 8, dx: 0.0, dy: -1.0, bloco: 0 }]);
    assert_eq!(p.palavra(56.0, 470.0).map(|r| p.texto(r)).as_deref(), Some("PLANTA"));
    assert_eq!(p.posicao(56.0, 491.0), Some(1));
    assert_eq!(p.faixas(0..2), [[50.0, 500.0, 50.0, 480.0, 62.0, 500.0, 62.0, 480.0]]);
}
