// Included by session.rs for Command::LoadOlder.
                    {
                        if requested_symbol == symbol && requested_timeframe == timeframe {
                            let mut market = MarketRefresh {
                                source,
                                tv: &mut tv,
                            };
                            load_older(
                                &mut market,
                                client,
                                updates,
                                &mut cache,
                                &disk_cache,
                                &requested_symbol,
                                requested_timeframe,
                                feed,
                                before,
                                count,
                            )
                            .await;
                        } else {
                            let _ = updates
                                .send(Update::BarsOlderFailed {
                                    symbol: requested_symbol,
                                    timeframe: requested_timeframe,
                                })
                                .await;
                        }
                    }
