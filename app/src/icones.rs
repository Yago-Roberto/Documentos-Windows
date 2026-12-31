// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Yago Roberto Reis Costa
//! Os ícones do Fluent, da Microsoft (fluentui-system-icons 1.1.348, licença MIT em `app/icones/LICENSE`). O da tarja é nosso.

/// Cada ícone com o desenho de 20 e o de 16, para lugares pequenos.
macro_rules! icones {
    ($(($nome:ident, $grande:literal, $pequeno:literal),)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Icone { $($nome),* }

        impl Icone {
            pub const TODOS: &[Icone] = &[$(Icone::$nome),*];

            fn regulares(self) -> (&'static str, &'static str) {
                match self {
                    $(Icone::$nome => (include_str!(concat!("../icones/", $grande)), include_str!(concat!("../icones/", $pequeno))),)*
                }
            }
        }
    };
}

/// Os que também têm o desenho preenchido, para o item escolhido.
macro_rules! cheios {
    ($(($nome:ident, $arquivo:literal),)*) => {
        fn cheio(i: Icone) -> Option<&'static str> {
            match i {
                $(Icone::$nome => Some(include_str!(concat!("../icones/", $arquivo))),)*
                _ => None,
            }
        }
    };
}

icones! {
    (Buscar, "search_20_regular.svg", "search_16_regular.svg"),
    (Mais, "more_horizontal_20_regular.svg", "more_horizontal_16_regular.svg"),
    (Abrir, "add_20_regular.svg", "add_16_regular.svg"),
    (Relogio, "history_20_regular.svg", "history_16_regular.svg"),
    (Fechar, "dismiss_20_regular.svg", "dismiss_16_regular.svg"),
    (Certo, "checkmark_20_regular.svg", "checkmark_16_regular.svg"),
    (Lixo, "delete_20_regular.svg", "delete_16_regular.svg"),
    (Desfazer, "arrow_undo_20_regular.svg", "arrow_undo_16_regular.svg"),
    (Refazer, "arrow_redo_20_regular.svg", "arrow_redo_16_regular.svg"),
    (Menos, "subtract_20_regular.svg", "subtract_16_regular.svg"),
    (Marcar, "highlight_20_regular.svg", "highlight_16_regular.svg"),
    (Caneta, "pen_20_regular.svg", "pen_16_regular.svg"),
    (Texto, "text_t_20_regular.svg", "text_t_16_regular.svg"),
    (Assinar, "signature_20_regular.svg", "signature_16_regular.svg"),
    (Pasta, "folder_open_20_regular.svg", "folder_open_16_regular.svg"),
    (Imagem, "image_20_regular.svg", "image_16_regular.svg"),
    (Tarjar, "tarja_20_regular.svg", "tarja_20_regular.svg"),
    (Cima, "chevron_up_20_regular.svg", "chevron_up_16_regular.svg"),
    (Baixo, "chevron_down_20_regular.svg", "chevron_down_16_regular.svg"),
    (Ferramentas, "toolbox_20_regular.svg", "toolbox_16_regular.svg"),
    (Converter, "arrow_sync_20_regular.svg", "arrow_sync_16_regular.svg"),
    (Juntar, "merge_20_regular.svg", "merge_16_regular.svg"),
    (Dividir, "document_split_hint_20_regular.svg", "document_split_hint_16_regular.svg"),
    (Organizar, "grid_20_regular.svg", "grid_16_regular.svg"),
    (Comprimir, "arrow_minimize_20_regular.svg", "arrow_minimize_16_regular.svg"),
    (Fotos, "image_multiple_20_regular.svg", "image_multiple_16_regular.svg"),
    (Ler, "scan_text_20_regular.svg", "scan_text_16_regular.svg"),
    (Formulario, "form_20_regular.svg", "form_20_regular.svg"),
    (Senha, "lock_closed_20_regular.svg", "lock_closed_16_regular.svg"),
    (Renomear, "rename_20_regular.svg", "rename_16_regular.svg"),
    (Girar, "arrow_rotate_clockwise_20_regular.svg", "arrow_rotate_clockwise_16_regular.svg"),
    (Esquerda, "arrow_left_20_regular.svg", "arrow_left_16_regular.svg"),
    (Direita, "arrow_right_20_regular.svg", "arrow_right_16_regular.svg"),
    (Configuracoes, "settings_20_regular.svg", "settings_16_regular.svg"),
    (Painel, "panel_left_20_regular.svg", "panel_left_16_regular.svg"),
    (Imprimir, "print_20_regular.svg", "print_16_regular.svg"),
    (Salvar, "save_20_regular.svg", "save_16_regular.svg"),
    (Maximizar, "square_20_regular.svg", "square_16_regular.svg"),
    (Restaurar, "square_multiple_20_regular.svg", "square_multiple_16_regular.svg"),
    (Largura, "arrow_fit_20_regular.svg", "arrow_fit_16_regular.svg"),
    (Inteira, "page_fit_20_regular.svg", "page_fit_16_regular.svg"),
    (Pdf, "document_pdf_20_regular.svg", "document_pdf_16_regular.svg"),
    (Livro, "book_open_20_regular.svg", "book_open_16_regular.svg"),
    (Tabela, "document_table_20_regular.svg", "document_table_16_regular.svg"),
    (Escrito, "document_text_20_regular.svg", "document_text_16_regular.svg"),
    (Papel, "document_20_regular.svg", "document_16_regular.svg"),
    (Juntos, "document_add_20_regular.svg", "document_add_16_regular.svg"),
    (Lua, "weather_moon_20_regular.svg", "weather_moon_16_regular.svg"),
    (Camadas, "layer_diagonal_20_regular.svg", "layer_diagonal_16_regular.svg"),
    (Cores, "color_20_regular.svg", "color_16_regular.svg"),
    (Fora, "open_20_regular.svg", "open_16_regular.svg"),
    (Codigo, "code_20_regular.svg", "code_16_regular.svg"),
    (GirarAntes, "arrow_rotate_counterclockwise_20_regular.svg", "arrow_rotate_counterclockwise_16_regular.svg"),
    (Duplicar, "document_multiple_20_regular.svg", "document_multiple_16_regular.svg"),
    (EmBranco, "document_one_page_add_20_regular.svg", "document_one_page_add_16_regular.svg"),
    (DeArquivo, "document_arrow_left_20_regular.svg", "document_arrow_left_16_regular.svg"),
    (Extrair, "document_arrow_right_20_regular.svg", "document_arrow_right_16_regular.svg"),
    (Numerar, "document_page_number_20_regular.svg", "document_page_number_20_regular.svg"),
    (Cortar, "crop_20_regular.svg", "crop_16_regular.svg"),
    (Inverter, "arrow_swap_20_regular.svg", "arrow_swap_16_regular.svg"),
    (Recortar, "cut_20_regular.svg", "cut_16_regular.svg"),
    (Copiar, "copy_20_regular.svg", "copy_16_regular.svg"),
    (Colar, "clipboard_paste_20_regular.svg", "clipboard_paste_16_regular.svg"),
    (Sobre, "info_20_regular.svg", "info_16_regular.svg"),
    (Distancia, "line_20_regular.svg", "line_20_regular.svg"),
    (Perimetro, "shapes_20_regular.svg", "shapes_16_regular.svg"),
    (Area, "data_area_20_regular.svg", "data_area_20_regular.svg"),
    (Prender, "resize_20_regular.svg", "resize_16_regular.svg"),
    (Exportar, "arrow_export_ltr_20_regular.svg", "arrow_export_ltr_16_regular.svg"),
    (Sublinhar, "text_underline_20_regular.svg", "text_underline_16_regular.svg"),
    (Riscar, "text_strikethrough_20_regular.svg", "text_strikethrough_16_regular.svg"),
    (Nota, "note_20_regular.svg", "note_16_regular.svg"),
    (Formas, "shapes_20_regular.svg", "shapes_16_regular.svg"),
    (Comentarios, "comment_multiple_20_regular.svg", "comment_multiple_16_regular.svg"),
    (Editar, "edit_20_regular.svg", "edit_16_regular.svg"),
    (Comentar, "comment_20_regular.svg", "comment_16_regular.svg"),
    (Medir, "ruler_20_regular.svg", "ruler_16_regular.svg"),
    (Vassoura, "broom_20_regular.svg", "broom_16_regular.svg"),
    (Comparar, "item_compare_20_regular.svg", "item_compare_16_regular.svg"),
    (Acrescentar, "add_20_regular.svg", "add_16_regular.svg"),
    (Trocar, "arrow_swap_20_regular.svg", "arrow_swap_16_regular.svg"),
    (Cabecalho, "document_header_footer_20_regular.svg", "document_header_footer_16_regular.svg"),
    (Marca, "drop_20_regular.svg", "drop_16_regular.svg"),
    (Licenca, "document_ribbon_20_regular.svg", "document_ribbon_16_regular.svg"),
}

cheios! {
    (Relogio, "history_20_filled.svg"),
    (Ferramentas, "toolbox_20_filled.svg"),
    (Converter, "arrow_sync_20_filled.svg"),
    (Configuracoes, "settings_20_filled.svg"),
    (Marcar, "highlight_20_filled.svg"),
    (Caneta, "pen_20_filled.svg"),
    (Texto, "text_t_20_filled.svg"),
    (Assinar, "signature_20_filled.svg"),
}

/// O desenho para o tamanho [lado] e a medida dele em pontos.
pub fn svg(i: Icone, lado: f32, preenchido: bool) -> (&'static str, f32) {
    if let Some(s) = cheio(i).filter(|_| preenchido) {
        return (s, 20.0);
    }
    let (grande, pequeno) = i.regulares();
    let s = if lado <= 16.0 { pequeno } else { grande };
    // Alguns não têm o desenho de 16
    (s, if s.contains("viewBox=\"0 0 16 16\"") { 16.0 } else { 20.0 })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn todo_icone_aparece_no_tamanho_pedido() {
        for i in Icone::TODOS {
            for (lado, preenchido) in [(16.0, false), (20.0, false), (20.0, true)] {
                let (s, medida) = svg(*i, lado, preenchido);
                let m = nucleo::leitor::desenho(s, 40.0 / medida).unwrap_or_else(|e| panic!("{i:?}: {e}"));
                assert_eq!((m.w, m.h), (40, 40), "{i:?}");
                let pintados = m.rgb.chunks(3).filter(|p| p[0] < 128).count();
                assert!((20..1200).contains(&pintados), "{i:?} com {pintados} pontos");
            }
        }
    }
}
