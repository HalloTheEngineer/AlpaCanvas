// Included by session.rs. Shares the session scope so the loop stays readable.
                    {
                        let next_feed = match next_feed {
                            Feed::Sip => Feed::Sip,
                            _ => Feed::Iex,
                        };
                        let next_refresh_secs = next_refresh_secs.max(10);
                        let next_account_secs = next_account_secs.max(5);
                        let next_quote_secs = next_quote_secs.max(5);
                        if next_source != source {
                            source = next_source;
                            cache.clear();
                            quotes.reset(feed);
                            benchmark_memory.clear();
                            streams.abort();
                            tv.reset();
                            tv_live.stop();
                            let _ = updates
                                .send(Update::Settings {
                                    feed,
                                    market_data: source,
                                })
                                .await;
                            let _ = updates
                                .send(Update::Loading {
                                    symbol: symbol.clone(),
                                    timeframe,
                                })
                                .await;
                            {
                                let mut market = MarketRefresh {
                                    source,
                                    tv: &mut tv,
                                };
                                if refresh_bars(
                                    &mut market,
                                    client,
                                    updates,
                                    RefreshTarget {
                                        symbol: &symbol,
                                        timeframe,
                                        feed,
                                        fallback: selection.fallback,
                                        selection_changes,
                                    },
                                    &mut cache,
                                    true,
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
                                && benchmark_visible
                                && serve_benchmark(
                                    client,
                                    updates,
                                    equity_range,
                                    equity_reporting,
                                    market_open,
                                    refresh_secs,
                                    true,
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
                            last_benchmark = Instant::now();
                        }
                        if next_feed != feed {
                            feed = next_feed;
                            benchmark_memory.clear();
                            if source == MarketDataSource::Alpaca {
                                cache.clear();
                                quotes.reset(feed);
                                streams.abort();
                                let _ = updates
                                    .send(Update::Settings {
                                        feed,
                                        market_data: source,
                                    })
                                    .await;
                                let _ = updates
                                    .send(Update::Loading {
                                        symbol: symbol.clone(),
                                        timeframe,
                                    })
                                    .await;
                                {
                                    let mut market = MarketRefresh {
                                        source,
                                        tv: &mut tv,
                                    };
                                    if refresh_bars(
                                        &mut market,
                                        client,
                                        updates,
                                        RefreshTarget {
                                            symbol: &symbol,
                                            timeframe,
                                            feed,
                                            fallback: selection.fallback,
                                            selection_changes,
                                        },
                                        &mut cache,
                                        true,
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
                                last_refresh = Instant::now();
                                last_quotes = Instant::now();
                            } else {
                                let _ = updates
                                    .send(Update::Settings {
                                        feed,
                                        market_data: source,
                                    })
                                    .await;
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
                                    true,
                                    &equity_memory,
                                    &mut benchmark_memory,
                                    feed,
                                )
                                .await
                                    == Step::Retry
                            {
                                return Outcome::Retry;
                            }
                            last_benchmark = Instant::now();
                        }
                        if next_refresh_secs != refresh_secs {
                            refresh_secs = next_refresh_secs;
                            last_refresh = Instant::now();
                        }
                        if next_account_secs != account_refresh_secs {
                            account_refresh_secs = next_account_secs;
                            last_account = Instant::now();
                        }
                        if next_quote_secs != quote_refresh_secs {
                            quote_refresh_secs = next_quote_secs;
                            last_quotes = Instant::now();
                        }
                    }
