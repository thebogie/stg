use yew::prelude::*;

pub const CATALOG_PAGE_SIZE: u32 = 20;

#[derive(Properties, PartialEq)]
pub struct PaginationBarProps {
    pub page: u32,
    pub page_size: u32,
    pub total: u64,
    pub on_page_change: Callback<u32>,
}

#[function_component(PaginationBar)]
pub fn pagination_bar(props: &PaginationBarProps) -> Html {
    if props.total <= props.page_size as u64 {
        return html! {};
    }

    let current_page = props.page.max(1);
    let page_size = props.page_size.max(1);
    let total_pages = ((props.total as f64) / (page_size as f64)).ceil() as u32;
    let start = (current_page - 1) * page_size + 1;
    let end = (current_page * page_size).min(props.total as u32);
    let on_page_change = props.on_page_change.clone();

    html! {
        <div class="bg-white px-4 py-3 flex items-center justify-between border-t border-gray-200 sm:px-6" data-testid="catalog-pagination">
            <div class="flex-1 flex justify-between sm:hidden">
                <button
                    type="button"
                    onclick={{
                        let on_page_change = on_page_change.clone();
                        Callback::from(move |_| {
                            if current_page > 1 {
                                on_page_change.emit(current_page - 1);
                            }
                        })
                    }}
                    disabled={current_page <= 1}
                    class="relative inline-flex items-center px-4 py-2 border border-gray-300 text-sm font-medium rounded-md text-gray-700 bg-white hover:bg-gray-50 disabled:opacity-50"
                >
                    {"Previous"}
                </button>
                <button
                    type="button"
                    onclick={{
                        let on_page_change = on_page_change.clone();
                        Callback::from(move |_| on_page_change.emit(current_page + 1))
                    }}
                    disabled={current_page >= total_pages}
                    class="ml-3 relative inline-flex items-center px-4 py-2 border border-gray-300 text-sm font-medium rounded-md text-gray-700 bg-white hover:bg-gray-50 disabled:opacity-50"
                >
                    {"Next"}
                </button>
            </div>
            <div class="hidden sm:flex-1 sm:flex sm:items-center sm:justify-between">
                <p class="text-sm text-gray-700">
                    {"Showing "}
                    <span class="font-medium">{start}</span>
                    {" to "}
                    <span class="font-medium">{end}</span>
                    {" of "}
                    <span class="font-medium">{props.total}</span>
                    {" results"}
                </p>
                <nav class="relative z-0 inline-flex rounded-md shadow-sm -space-x-px">
                    <button
                        type="button"
                        onclick={{
                            let on_page_change = on_page_change.clone();
                            Callback::from(move |_| {
                                if current_page > 1 {
                                    on_page_change.emit(current_page - 1);
                                }
                            })
                        }}
                        disabled={current_page <= 1}
                        class="relative inline-flex items-center px-2 py-2 rounded-l-md border border-gray-300 bg-white text-sm font-medium text-gray-500 hover:bg-gray-50 disabled:opacity-50"
                    >
                        {"Previous"}
                    </button>
                    <button
                        type="button"
                        onclick={{
                            let on_page_change = on_page_change.clone();
                            Callback::from(move |_| on_page_change.emit(current_page + 1))
                        }}
                        disabled={current_page >= total_pages}
                        class="relative inline-flex items-center px-2 py-2 rounded-r-md border border-gray-300 bg-white text-sm font-medium text-gray-500 hover:bg-gray-50 disabled:opacity-50"
                    >
                        {"Next"}
                    </button>
                </nav>
            </div>
        </div>
    }
}
