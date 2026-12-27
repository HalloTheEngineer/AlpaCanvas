// Included by session.rs. Shares the session scope so the loop stays readable.
                    {
                        if next && !active {
                            let selected_live =
                                market_open || Market::from_symbol(&symbol).is_crypto();
                            let key = (symbol.clone(), timeframe, feed);
                            let full = cache
                                .get(&key)
                                .map(|series| {
                                    series.full_at.elapsed()
                                        >= full_bars_interval(selected_live)
                                })
                                .unwrap_or(true);
                            let was_ok = symbol_ok;
                            {
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                if refresh_bars(
                                    &mut market,
                                    client,
                                    updates,
                                    RefreshTarget { symbol: &symbol, timeframe, feed, fallback: selection.fallback, selection_changes },
                                    &mut cache,
                                    full,
                                    &disk_cache,
                                    &mut symbol_ok,
                                    &mut invalid_symbols,
                                )
                                .await
                                    == Step::Retry
                                {
                                    return Outcome::Retry;
                                }
                            }
                            let positions_before = position_symbols.clone();
                            if refresh_account(
                                client,
                                updates,
                                &mut snapshot,
                                &mut account_id,
                                &mut market_open,
                                &mut position_symbols,
                            )
                            .await
                                == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            last_account = Instant::now();
                            if was_ok != symbol_ok || positions_before != position_symbols {
                                restart_streams(
                                    &mut streams,
                                    client,
                                    source,
                                    &symbol,
                                    symbol_ok,
                                    watchlist.as_slice(),
                                    &position_symbols,
                                    feed,
                                    updates,
                                );
                            }
                            {
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                refresh_market_quotes(
                                    &mut market,
                                    client,
                                    updates,
                                    &mut quotes,
                                    watchlist.as_slice(),
                                    feed,
                                    market_open,
                                    &invalid_symbols,
                                )
                                .await;
                            }
                            if equity_visible
                                && serve_equity(
                                    client,
                                    updates,
                                    equity_range, equity_reporting,
                                    market_open,
                                    refresh_secs,
                                    false,
                                    &mut equity_memory,
                                    &equity_cache,
                                    &mut account_id,
                                )
                                .await
                                    == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            if equity_visible
                                && benchmark_visible
                                && serve_benchmark(
                                    client,
                                    updates,
                                    equity_range,
                                    equity_reporting,
                                    market_open,
                                    refresh_secs,
                                    false,
                                    &equity_memory,
                                    &mut benchmark_memory,
                                    feed,
                                )
                                .await
                                    == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            last_refresh = Instant::now();
                            last_quotes = Instant::now();
                            last_equity = Instant::now();
                            last_benchmark = Instant::now();
                        }
                        active = next;
                    }
