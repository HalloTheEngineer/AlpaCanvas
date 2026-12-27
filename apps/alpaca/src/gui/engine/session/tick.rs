// Included by session.rs. Shares the session scope so the loop stays readable.
            {
                if streams.is_finished() {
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

                tv_live.apply(
                    updates,
                    Some(TvChartRequest {
            symbol: symbol.clone(),
            timeframe,
            extended: chart_extended,
        }),
                    &quote_symbols(&symbol, watchlist),
                    source == MarketDataSource::TradingView,
                );

                if tv.take_session_lost() {
                    let _ = crate::tv_session::clear(options);
                    let _ = updates
                        .send(Update::TradingViewAccount { account: None })
                        .await;
                }

                if !active {
                    continue;
                }

                if last_account.elapsed()
                    >= account_interval(market_open, account_refresh_secs)
                {
                    let before = position_symbols.clone();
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
                    if before != position_symbols {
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
                    last_account = Instant::now();
                }

                let session_live = market_open || extended_hours_active(Utc::now());
                let selected_live = session_live || Market::from_symbol(&symbol).is_crypto();
                // Live bars keep the TradingView chart current; the periodic
                // fetch is a slower reconciliation pass.
                let chart_every = if source == MarketDataSource::TradingView {
                    full_bars_interval(selected_live)
                } else {
                    refresh_interval(selected_live, refresh_secs)
                };
                if last_refresh.elapsed() >= chart_every {
                    let key = (symbol.clone(), timeframe, feed);
                    let full = cache
                        .get(&key)
                        .map(|series| series.full_at.elapsed() >= full_bars_interval(selected_live))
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
                    if was_ok != symbol_ok {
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
                    last_refresh = Instant::now();
                }

                let quotes_live = session_live || any_crypto(&symbol, watchlist);
                // TradingView quotes stream over the live socket; keep polling
                // only for Alpaca, plus the one-shot refreshes on selection and
                // watchlist changes.
                if source == MarketDataSource::Alpaca
                    && last_quotes.elapsed() >= quote_interval(quotes_live, quote_refresh_secs)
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
                    last_quotes = Instant::now();
                }

                if news_prefs.notifications
                    && last_news.elapsed() >= Duration::from_secs(news_prefs.poll_secs)
                {
                    let symbols = match news_prefs.scope {
                        crate::gui::news::NewsScope::Watchlist => {
                            let mut all = vec![symbol.clone()];
                            all.extend(watchlist.iter().cloned());
                            all
                        }
                        crate::gui::news::NewsScope::Selected => vec![symbol.clone()],
                    };
                    last_news_articles = news::refresh(
                        client,
                        &mut tv,
                        updates,
                        network,
                        &feed_client,
                        &mut feed_etags,
                        &symbols,
                        &news_prefs,
                        &last_news_articles,
                        None,
                    )
                    .await;
                    last_news = Instant::now();
                }

                if equity_visible
                    && last_equity.elapsed() >= equity_interval(market_open, refresh_secs)
                {
                    if serve_equity(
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
                    last_equity = Instant::now();
                }

                if equity_visible
                    && benchmark_visible
                    && last_benchmark.elapsed() >= equity_interval(market_open, refresh_secs)
                {
                    if serve_benchmark(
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
                    last_benchmark = Instant::now();
                }
            }
